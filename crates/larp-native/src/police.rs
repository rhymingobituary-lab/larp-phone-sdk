//! What the police have on the player, and making them forget it.
//!
//! Names from OpenRage (MIT). What the calls take was read from the game's 1.0.2.1 code.

use crate::native::{hashes, EntityHandle, NativeRegistry, NativeValue};
use crate::tick::GameContext;

/// All police by the name the game's own scripts use, `law`, and the ones the player has to do with
/// where they are. Every force keeps its own record of the player as well.
const LAW: u32 = 0x11CA_4541;
const LOCAL: u32 = 0;

/// Asks whether these police would know the player. There are two records to look in, what the ones on
/// the case know and what is remembered beyond it. With neither switched on the game always says no.
fn knows_player_args(player: EntityHandle, police: u32) -> [NativeValue; 6] {
    let (on_the_case, remembered, only_from_here) = (true, true, false);
    [
        NativeValue::Handle(player),
        NativeValue::Hash(police),
        NativeValue::Bool(on_the_case),
        NativeValue::Int(0), // not used by the game
        NativeValue::Bool(remembered),
        NativeValue::Bool(only_from_here),
    ]
}

/// What the police have on the player. `None` is what the game did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoliceFile {
    /// Hollow stars too, for when they do not know that it was the player.
    pub wanted_level: Option<i32>,
    pub score: Option<i32>,
    /// The case each force is on, or -1.
    pub cases: Vec<Option<i32>>,
    /// Those the player was in before that are open still, with their red stars, though the game no
    /// longer has them down as the player's.
    pub left_open: Option<Vec<i32>>,
    pub pursuers: Option<i32>,
    pub evasion: Option<i32>,
    /// Whether they would know the player by their looks, their face or their vehicle: the red stars.
    pub looks: Option<bool>,
    pub face: Option<bool>,
    pub vehicle: Option<bool>,
}

impl PoliceFile {
    /// Everything that makes the police go after the player, or know them on sight.
    pub fn held(&self) -> Vec<&'static str> {
        [
            ("stars", self.wanted_level.is_some_and(|level| level > 0)),
            ("crimes", self.score.is_some_and(|score| score > 0)),
            ("open case", self.cases.iter().flatten().any(|&case| case != -1)),
            ("old case", self.left_open.as_ref().is_some_and(|cases| !cases.is_empty())),
            ("pursuit", self.pursuers.is_some_and(|count| count > 0)),
            ("clothes", self.looks == Some(true)),
            ("face", self.face == Some(true)),
            ("vehicle", self.vehicle == Some(true)),
        ]
        .into_iter()
        .filter_map(|(what, is_held)| is_held.then_some(what))
        .collect()
    }

    pub fn is_wanted(&self) -> bool {
        !self.held().is_empty()
    }

    /// Whether the game has answered everything, and has nothing on the player.
    pub fn is_clean(&self) -> bool {
        !self.is_wanted()
            && self.wanted_level.is_some()
            && self.score.is_some()
            && self.pursuers.is_some()
            && !self.cases.is_empty()
            && self.cases.iter().all(Option::is_some)
            && self.left_open.is_some()
            && [self.looks, self.face, self.vehicle].iter().all(Option::is_some)
    }
}

/// `true` if any of them does, and `None` if none does but not all have answered.
fn any_knows(answers: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    answers.into_iter().fold(Some(false), |known, answer| match (known, answer) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    })
}

/// The police one player has had to do with: which forces, and which cases by number.
#[derive(Debug)]
pub struct Police {
    player: EntityHandle,
    forces: Vec<u32>,
    cases: Vec<i32>,
}

impl Default for Police {
    fn default() -> Self {
        Self { player: EntityHandle::ZERO, forces: vec![LAW, LOCAL], cases: Vec::new() }
    }
}

impl Police {
    const MOST_CASES: usize = 16;
    const MOST_FORCES: usize = 6;

    /// Keeps in mind which force the player has to do with now, and which cases they are in. Needs to be
    /// called often, so that a case is dropped before the game gives its number to someone else's.
    pub fn note(&mut self, ctx: GameContext, registry: &NativeRegistry, player: EntityHandle) {
        self.is_about(player);
        self.drop_over(|case| is_open(ctx, registry, case));
        let ped = NativeValue::Handle(player);
        if let Ok(NativeValue::Hash(force)) = ctx.call(registry, hashes::GET_LAW_FACTION_OF_PED, &[ped]) {
            self.note_force(force);
        }
        for force in self.forces.clone() {
            self.note_case(case_of(ctx, registry, player, force));
        }
    }

    /// What was noted of another character says nothing about this one.
    fn is_about(&mut self, player: EntityHandle) {
        if self.player != player {
            *self = Self { player, ..Self::default() };
        }
    }

    fn drop_over(&mut self, is_open: impl Fn(i32) -> Option<bool>) {
        self.cases.retain(|&case| is_open(case) != Some(false));
    }

    fn note_force(&mut self, force: u32) {
        if !self.forces.contains(&force) {
            if self.forces.len() == Self::MOST_FORCES {
                // Never the first two, which stand for all of them and for the local ones.
                self.forces.remove(2);
            }
            self.forces.push(force);
        }
    }

    fn note_case(&mut self, case: Option<i32>) {
        if let Some(case) = case.filter(|case| *case != -1 && !self.cases.contains(case)) {
            if self.cases.len() == Self::MOST_CASES {
                self.cases.remove(0);
            }
            self.cases.push(case);
        }
    }

    pub fn file(&self, ctx: GameContext, registry: &NativeRegistry, player: EntityHandle) -> PoliceFile {
        const KNOWN: i32 = 3;
        let ped = NativeValue::Handle(player);
        let ask = |native, args: &[NativeValue]| match ctx.call(registry, native, args) {
            Ok(NativeValue::Int(answer)) => Some(answer),
            _ => None,
        };
        let known_by = |native| {
            any_knows(self.forces.iter().map(|&force| {
                ask(native, &knows_player_args(player, force)).map(|answer| answer == KNOWN)
            }))
        };
        let cases: Vec<_> = self.forces.iter().map(|&force| case_of(ctx, registry, player, force)).collect();
        PoliceFile {
            wanted_level: stars(ctx, registry, player, &distinct_cases(cases.iter().copied())),
            score: ask(hashes::GET_WANTED_SCORE, &[ped]),
            cases,
            left_open: self.left_open(ctx, registry),
            pursuers: ask(hashes::GET_NUM_LAW_PURSUERS, &[ped]),
            evasion: ask(hashes::GET_EVASION_STATE_FOR_PED, &[ped, NativeValue::Int(0), NativeValue::Bool(true)]),
            looks: known_by(hashes::GET_RECOGNITION_STATE_FOR_PED_APPEARANCE),
            face: known_by(hashes::GET_RECOGNITION_STATE_FOR_PED_IDENTITY),
            vehicle: known_by(hashes::GET_RECOGNITION_STATE_FOR_PED_VEHICLE),
        }
    }

    fn left_open(&self, ctx: GameContext, registry: &NativeRegistry) -> Option<Vec<i32>> {
        let mut open = Vec::new();
        for &case in &self.cases {
            if is_open(ctx, registry, case)? {
                open.push(case);
            }
        }
        Some(open)
    }

    /// Closes the cases that are open still, and tells which and whether the game took the call. Only
    /// for a player who should have none.
    pub fn close_cases(&self, ctx: GameContext, registry: &NativeRegistry) -> Vec<(i32, bool)> {
        let is_left = |case: &i32| is_open(ctx, registry, *case) == Some(true);
        let close = |case: i32| (case, ctx.call(registry, hashes::DELETE_INCIDENT, &[NativeValue::Int(case)]).is_ok());
        self.cases.iter().copied().filter(is_left).map(close).collect()
    }

    /// Makes the police forget the player's crimes, what they look like and the vehicle they are in, or
    /// were last. Tells `done` of every step, and whether the game took the call.
    pub fn forget(
        &self,
        ctx: GameContext,
        registry: &NativeRegistry,
        player: EntityHandle,
        done: &mut dyn FnMut(&str, bool),
    ) {
        let ped = NativeValue::Handle(player);
        let mut step = |what: &str, native: u64, args: &[NativeValue]| done(what, ctx.call(registry, native, args).is_ok());
        // The game's own way back to no stars comes first, while all it goes by is still there. Beside the
        // player it stops the officers around, their vehicles and whoever is with the player. Clearing
        // the level alone leaves out any case that has someone else down as the suspect.
        step("set wanted level 0", hashes::SET_PLAYER_WANTED_LEVEL, &[ped, NativeValue::Int(0)]);
        // Stars that have turned red are not in the wanted level: the police know what the player looks
        // like. That goes first, while the case it belongs to is still open, or it would outlive it.
        self.forget_description(player, &mut step);
        for record in [false, true] {
            step("clear crime record", hashes::CLEAR_CRIME_RECORD_FOR_PED, &[ped, NativeValue::Bool(record)]);
        }
        step("discard crimes", hashes::DISCARD_CRIMES_OF_PED, &[ped]);
        step("end police response", hashes::END_LAW_RESPONSE_FOR_PED, &[ped]);
        step("clear wanted level", hashes::CLEAR_PLAYER_WANTED_LEVEL, &[ped]);
        // And again as the game's scripts do it, once the level is cleared.
        self.forget_description(player, &mut step);
        let last_too = NativeValue::Bool(true);
        if let Ok(NativeValue::Handle(vehicle)) = ctx.call(registry, hashes::GET_VEHICLE_PED_IS_IN, &[ped, last_too]) {
            if vehicle.is_valid() {
                let unmark = [NativeValue::Handle(vehicle), NativeValue::Bool(false)];
                step("vehicle not stolen", hashes::SET_VEHICLE_IS_STOLEN, &unmark);
                step("vehicle not wanted", hashes::SET_VEHICLE_IS_WANTED, &unmark);
            }
        }
    }

    /// In the order of the game's own scripts: witnesses first, then the case, then what is remembered
    /// beyond it.
    fn forget_description(&self, player: EntityHandle, step: &mut dyn FnMut(&str, u64, &[NativeValue])) {
        let (ped, law) = (NativeValue::Handle(player), NativeValue::Hash(LAW));
        let (and_all_under_them, of_anyone) = (NativeValue::Bool(true), NativeValue::Handle(EntityHandle::ZERO));
        step("witnesses forget", hashes::ABSOLVE_PED_FROM_WITNESSES, &[ped, law, and_all_under_them]);
        for &force in &self.forces {
            let force = NativeValue::Hash(force);
            step("force forgets description", hashes::CLEAR_PED_LAW_JURISDICTION, &[ped, force]);
            step("force forgets records", hashes::ABSOLVE_PED_WITNESS_RECORDS, &[ped, force, of_anyone]);
        }
        step("all police forget records", hashes::RESET_ENTITY_LAW_RECORDS_FOR_FACTION, &[ped, law]);
    }
}

/// Whether this case still goes on, or `None` if the game did not say.
fn is_open(ctx: GameContext, registry: &NativeRegistry, case: i32) -> Option<bool> {
    let or_unknown = NativeValue::Bool(true);
    match ctx.call(registry, hashes::IS_INCIDENT_VALID, &[NativeValue::Int(case), or_unknown]) {
        Ok(NativeValue::Bool(is_open)) => Some(is_open),
        _ => None,
    }
}

/// The cases the player is wanted for, by number, even if the police do not know that it was them.
pub fn open_cases(ctx: GameContext, registry: &NativeRegistry, player: EntityHandle) -> Vec<u32> {
    distinct_cases([LOCAL, LAW].map(|force| case_of(ctx, registry, player, force)))
}

/// The player's stars, with the hollow ones of `cases`, or `None` if the game did not say it all.
pub fn stars(ctx: GameContext, registry: &NativeRegistry, player: EntityHandle, cases: &[u32]) -> Option<i32> {
    let solid = match ctx.call(registry, hashes::GET_PLAYER_WANTED_LEVEL, &[NativeValue::Handle(player)]) {
        Ok(NativeValue::Int(level)) => Some(level),
        _ => None,
    };
    most_stars(solid, cases.iter().map(|&case| stars_of(ctx, registry, case)))
}

fn most_stars(solid: Option<i32>, of_cases: impl IntoIterator<Item = Option<i32>>) -> Option<i32> {
    of_cases.into_iter().fold(solid, |most, stars| Some(most?.max(stars?)))
}

/// Where the game writes about a case. As with all structs of its scripts it steps over a header of 8
/// bytes, and what follows has to be on a boundary of 16.
#[repr(C, align(16))]
struct CaseInfo {
    _before: u64,
    header: u64,
    /// 0x66 bytes of it are used.
    fields: [i32; 28],
}

impl CaseInfo {
    const fn new() -> Self {
        Self { _before: 0, header: 0, fields: [0; 28] }
    }

    fn for_the_game(&mut self) -> u64 {
        // Made from the whole, as the game writes beyond the header.
        &raw mut *self as u64 + std::mem::offset_of!(Self, header) as u64
    }

    fn stars(&self) -> i32 {
        // SAFETY: a field of `self`, which the game wrote through a pointer.
        unsafe { std::ptr::read_volatile(&raw const self.fields[0x44 / 4]) }
    }
}

fn stars_of(ctx: GameContext, registry: &NativeRegistry, case: u32) -> Option<i32> {
    let mut info = CaseInfo::new();
    let or_unknown = NativeValue::Bool(true);
    let args = [NativeValue::Int(i32::try_from(case).ok()?), NativeValue::U64(info.for_the_game()), or_unknown];
    let asked = ctx.call(registry, hashes::GET_WANTED_INCIDENT_INFO, &args);
    (asked == Ok(NativeValue::Bool(true))).then(|| info.stars())
}

fn distinct_cases(answers: impl IntoIterator<Item = Option<i32>>) -> Vec<u32> {
    let mut cases = Vec::new();
    for case in answers.into_iter().flatten().filter_map(|case| u32::try_from(case).ok()) {
        if !cases.contains(&case) {
            cases.push(case);
        }
    }
    cases
}

/// Asks for the case of these police, even if they do not know that it was the player.
fn case_args(player: EntityHandle, force: u32) -> [NativeValue; 3] {
    let or_unknown = NativeValue::Bool(true);
    [NativeValue::Handle(player), NativeValue::Hash(force), or_unknown]
}

fn case_of(ctx: GameContext, registry: &NativeRegistry, player: EntityHandle, force: u32) -> Option<i32> {
    match ctx.call(registry, hashes::GET_WANTED_INCIDENT_FOR_PED, &case_args(player, force)) {
        Ok(NativeValue::Int(case)) => Some(case),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean() -> PoliceFile {
        PoliceFile {
            wanted_level: Some(0),
            score: Some(0),
            cases: vec![Some(-1), Some(-1)],
            left_open: Some(vec![]),
            pursuers: Some(0),
            evasion: Some(0),
            looks: Some(false),
            face: Some(false),
            vehicle: Some(false),
        }
    }

    #[test]
    fn any_one_thing_they_have_makes_the_player_wanted() {
        assert!(clean().is_clean() && !clean().is_wanted());
        let wanted = [
            PoliceFile { wanted_level: Some(1), ..clean() },
            PoliceFile { score: Some(450), ..clean() },
            PoliceFile { cases: vec![Some(-1), Some(7)], ..clean() },
            PoliceFile { left_open: Some(vec![4]), ..clean() },
            PoliceFile { pursuers: Some(2), ..clean() },
            PoliceFile { looks: Some(true), ..clean() },
            PoliceFile { face: Some(true), ..clean() },
            PoliceFile { vehicle: Some(true), ..clean() },
        ];
        for file in wanted {
            assert!(file.is_wanted() && !file.is_clean(), "{file:?}");
        }
    }

    #[test]
    fn what_the_game_did_not_answer_is_not_clean() {
        let unknown = [
            PoliceFile { wanted_level: None, ..clean() },
            PoliceFile { score: None, ..clean() },
            PoliceFile { cases: vec![Some(-1), None], ..clean() },
            PoliceFile { cases: vec![], ..clean() },
            PoliceFile { left_open: None, ..clean() },
            PoliceFile { pursuers: None, ..clean() },
            PoliceFile { looks: None, ..clean() },
            PoliceFile { face: None, ..clean() },
            PoliceFile { vehicle: None, ..clean() },
        ];
        for file in unknown {
            assert!(!file.is_clean() && !file.is_wanted(), "{file:?}");
        }
    }

    #[test]
    fn a_case_that_several_forces_are_on_is_one_case() {
        assert_eq!(distinct_cases([Some(3), Some(3), Some(-1), None, Some(5)]), [3, 5]);
        assert_eq!(distinct_cases([Some(0), Some(0)]), [0], "the first case after loading is number 0");
        assert!(distinct_cases([Some(-1), None]).is_empty());
    }

    #[test]
    fn a_case_is_asked_for_even_if_nobody_knows_who_did_it() {
        // Hollow stars: the game keeps quiet about such a case unless the switch is on.
        assert_eq!(case_args(EntityHandle([1, 2]), LAW)[2], NativeValue::Bool(true));
    }

    #[test]
    fn hollow_stars_count_as_stars() {
        assert_eq!(most_stars(Some(0), [Some(2)]), Some(2), "the game's own count leaves them out");
        assert_eq!(most_stars(Some(3), [Some(1), Some(2)]), Some(3));
        assert_eq!(most_stars(Some(0), []), Some(0));
        assert_eq!(most_stars(Some(0), [Some(2), None]), None, "one it did not answer may have more");
        assert_eq!(most_stars(None, [Some(2)]), None);
    }

    #[test]
    fn the_stars_are_read_from_where_the_game_puts_them() {
        // The game steps over 8 bytes and then writes 16 at a time, 0x66 bytes in all. It crashes
        // unless what comes after those 8 is on a boundary of 16.
        let mut info = CaseInfo::new();
        let start = &raw const info as usize;
        let given = info.for_the_game() as usize;
        assert_eq!((given + 8) % 16, 0);
        assert!(given >= start && given + 8 + 0x70 <= start + std::mem::size_of::<CaseInfo>());
        // SAFETY: within `info`, as was just seen.
        unsafe { std::ptr::write_unaligned((given + 8 + 0x44) as *mut i32, 2) };
        assert_eq!(info.stars(), 2);
    }

    #[test]
    fn being_known_to_any_force_counts() {
        assert_eq!(any_knows([Some(false), None, Some(true)]), Some(true));
        assert_eq!(any_knows([Some(true), None]), Some(true));
        assert_eq!(any_knows([Some(false), None, Some(false)]), None);
        assert_eq!(any_knows([Some(false), Some(false)]), Some(false));
    }

    #[test]
    fn what_the_police_know_is_asked_of_both_their_records() {
        // The game looks in a record only where its switch is on, and otherwise says "not known".
        let on = NativeValue::Bool(true);
        let args = knows_player_args(EntityHandle([1, 2]), LAW);
        assert_eq!(args[1], NativeValue::Hash(crate::prop_set::name_hash("law")), "all police, by name");
        assert_eq!((args[2], args[4]), (on, on));
        assert_eq!(args[5], NativeValue::Bool(false), "wherever the player is");
    }

    #[test]
    fn a_case_that_is_over_is_forgotten_so_that_its_number_can_be_someone_elses() {
        let mut police = Police::default();
        [Some(4), Some(5), Some(6)].into_iter().for_each(|case| police.note_case(case));
        police.drop_over(|case| match case {
            4 => Some(false),
            5 => Some(true),
            _ => None,
        });
        assert_eq!(police.cases, [5, 6], "one the game says nothing about stays");
    }

    #[test]
    fn someone_else_starts_with_a_clean_slate() {
        let mut police = Police::default();
        let (one, other) = (EntityHandle([1, 0]), EntityHandle([2, 0]));
        police.is_about(one);
        police.note_case(Some(4));
        police.note_force(7);
        police.is_about(one);
        assert_eq!((police.cases.len(), police.forces.len()), (1, 3));
        police.is_about(other);
        assert_eq!((police.cases.len(), police.forces.len()), (0, 2));
    }

    #[test]
    fn forces_and_cases_are_noted_once_and_the_oldest_forgotten_first() {
        let mut police = Police::default();
        [Some(4), Some(5), Some(4), Some(-1), None].into_iter().for_each(|case| police.note_case(case));
        assert_eq!(police.cases, [4, 5]);
        (6..40).for_each(|case| police.note_case(Some(case)));
        assert!(police.cases.len() == Police::MOST_CASES && police.cases.last() == Some(&39) && !police.cases.contains(&4));

        [7, 7, 0].into_iter().for_each(|force| police.note_force(force));
        assert_eq!(police.forces, [LAW, LOCAL, 7], "the local ones are asked even if they have no name");
        (10..60).for_each(|force| police.note_force(force));
        assert_eq!(police.forces.len(), Police::MOST_FORCES);
        assert_eq!(police.forces[..2], [LAW, LOCAL], "these are always asked");
    }
}
