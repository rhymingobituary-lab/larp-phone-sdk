//! How the player left each vehicle of My Garage, to give it back that way.
//!
//! Kept in a record of its own: builds from before it existed still read the fleet's.

use std::collections::BTreeMap;

use larp_native::parts::PartsChange;
use larp_native::save::{SaveIdentity, SidecarStore, StoreError};
use larp_native::ui::ModNamespace;

const RECORD: &str = "my_car_looks";
const HEADER: &str = "LSALOOKS1";

/// The parts of each vehicle, by its id in the fleet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looks(BTreeMap<u64, Vec<u32>>);

impl Looks {
    pub fn of(&self, id: u64) -> Option<&[u32]> {
        self.0.get(&id).map(Vec::as_slice)
    }

    /// Takes in the parts of vehicle `id`. Returns whether that is news.
    pub fn keep(&mut self, id: u64, parts: Vec<u32>) -> bool {
        let is_same = self.of(id).is_some_and(|kept| PartsChange::between(kept, &parts).is_none());
        if parts.is_empty() || is_same {
            return false;
        }
        self.0.insert(id, parts);
        true
    }

    pub fn forget_all_but(&mut self, is_owned: impl Fn(u64) -> bool) {
        self.0.retain(|&id, _| is_owned(id));
    }

    pub fn save(&self, store: &SidecarStore, save_id: SaveIdentity) -> Result<(), StoreError> {
        let mut out = format!("{HEADER}\n");
        for (id, parts) in &self.0 {
            let parts: Vec<String> = parts.iter().map(|part| format!("{part:08x}")).collect();
            out.push_str(&format!("look={id}|{}\n", parts.join(",")));
        }
        store.commit_named(save_id, save_id, ModNamespace::WalkInDealers, RECORD, out.as_bytes())
    }

    pub fn load(store: &SidecarStore, save_id: SaveIdentity) -> Result<Self, StoreError> {
        let Some(bytes) = store.load_named(save_id, ModNamespace::WalkInDealers, RECORD)? else {
            return Ok(Self::default());
        };
        let raw = std::str::from_utf8(&bytes).map_err(|_| StoreError::CorruptRecord)?;
        Self::decode(raw).ok_or(StoreError::CorruptRecord)
    }

    fn decode(raw: &str) -> Option<Self> {
        let rows = raw.strip_prefix(HEADER)?;
        let look = |line: &str| {
            let (id, parts) = line.strip_prefix("look=")?.split_once('|')?;
            let parts: Result<Vec<u32>, _> = parts.split(',').map(|part| u32::from_str_radix(part, 16)).collect();
            Some((id.parse().ok()?, parts.ok()?))
        };
        rows.lines().filter(|line| !line.is_empty()).map(look).collect::<Option<_>>().map(Self)
    }
}

/// Fitting the kept parts to a vehicle that was just delivered, one look at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refit {
    unread: u8,
    is_fitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefitStep {
    /// The parts could not be read: look again.
    Wait,
    /// Fit these, then look again.
    Fit(Vec<u32>),
    Done,
    /// It cannot be given its look, so what it looks like now must not replace the one that is kept.
    GiveUp,
}

impl Refit {
    pub fn step(&mut self, kept: Option<&[u32]>, now: Option<&[u32]>) -> RefitStep {
        const MOST_UNREAD: u8 = 4;
        let Some(kept) = kept else {
            return RefitStep::Done;
        };
        let Some(now) = now else {
            self.unread += 1;
            return if self.unread < MOST_UNREAD { RefitStep::Wait } else { RefitStep::GiveUp };
        };
        let missing = PartsChange::between(now, kept).fitted;
        if missing.is_empty() {
            RefitStep::Done
        } else if std::mem::replace(&mut self.is_fitted, true) {
            RefitStep::GiveUp
        } else {
            RefitStep::Fit(missing)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_fitted_once_and_then_checked() {
        let mut refit = Refit::default();
        assert_eq!(refit.step(Some(&[1, 2]), Some(&[1])), RefitStep::Fit(vec![2]));
        assert_eq!(refit.clone().step(Some(&[1, 2]), Some(&[1, 2, 9])), RefitStep::Done);
        assert_eq!(refit.step(Some(&[1, 2]), Some(&[1])), RefitStep::GiveUp, "the game would not have it");
        assert_eq!(Refit::default().step(None, Some(&[1])), RefitStep::Done, "it never had one");
    }

    #[test]
    fn parts_that_cannot_be_read_are_looked_for_again_but_not_forever() {
        let mut refit = Refit::default();
        for _ in 0..3 {
            assert_eq!(refit.step(Some(&[1]), None), RefitStep::Wait);
        }
        assert_eq!(refit.step(Some(&[1]), None), RefitStep::GiveUp);
    }

    const HOME: SaveIdentity = SaveIdentity { slot: 1, generation: 1 };

    fn store(name: &str) -> SidecarStore {
        let dir = std::env::temp_dir().join(format!("larp_looks_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        SidecarStore::new(dir)
    }

    #[test]
    fn two_vehicles_of_one_model_keep_a_look_each_across_reloads() {
        let store = store("reload");
        let mut looks = Looks::default();
        assert!(looks.keep(4, vec![0xD418_625E, 7]));
        assert!(looks.keep(5, vec![9]));
        looks.save(&store, HOME).unwrap();
        let again = Looks::load(&store, HOME).unwrap();
        assert_eq!(again.of(4), Some(&[0xD418_625E, 7][..]));
        assert_eq!(again.of(5), Some(&[9][..]));
        assert_eq!(again.of(6), None);
    }

    #[test]
    fn only_a_new_look_is_worth_writing_down() {
        let mut looks = Looks::default();
        assert!(looks.keep(4, vec![1, 2]));
        assert!(!looks.keep(4, vec![2, 1]), "the order does not matter");
        assert!(looks.keep(4, vec![1, 3]));
        assert!(!looks.keep(4, vec![]), "nothing read is no look");
        assert_eq!(looks.of(4), Some(&[1, 3][..]));
    }

    #[test]
    fn a_vehicle_that_is_no_longer_owned_takes_its_look_along() {
        let mut looks = Looks::default();
        looks.keep(4, vec![1]);
        looks.keep(5, vec![2]);
        looks.forget_all_but(|id| id == 5);
        assert_eq!((looks.of(4), looks.of(5)), (None, Some(&[2][..])));
    }

    #[test]
    fn a_damaged_record_is_told_from_none() {
        let store = store("damaged");
        assert!(Looks::load(&store, HOME).unwrap().of(1).is_none());
        store.commit_named(HOME, HOME, ModNamespace::WalkInDealers, RECORD, b"LSALOOKS1\nlook=x|1").unwrap();
        assert!(Looks::load(&store, HOME).is_err());
    }
}
