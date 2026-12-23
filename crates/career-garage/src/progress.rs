//! Per-job level progression, settings (multiplier + job panel toggle), and sidecar persistence.

use larp_native::save::{SaveIdentity, SidecarStore, StoreError};
use larp_native::ui::ModNamespace;

use crate::jobs::JobKind;
use crate::pay::{Pay, MAX_JOB_LEVEL, ROUNDS_PER_LEVEL};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelChange {
    pub previous_level: u8,
    pub new_level: u8,
    pub total_rounds: u32,
}

impl LevelChange {
    pub const fn leveled_up(self) -> bool {
        self.new_level > self.previous_level
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    rounds_completed: [u32; 5],
    /// For WageSlave's own jobs.
    pub pay_multiplier: f64,
    pub show_job_panel: bool,
    pub luser: LuserSettings,
}

/// The settings of the Lüser app, for its own jobs only. Kept in a record of their own.
#[derive(Debug, Clone, PartialEq)]
pub struct LuserSettings {
    pub pay_multiplier: f64,
    pub passengers_react: bool,
}

impl LuserSettings {
    const RECORD: &str = "luser_settings";
    const MAGIC: &[u8; 8] = b"LUSR0001";

    pub const fn new() -> Self {
        Self { pay_multiplier: 1.0, passengers_react: true }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut out = Self::MAGIC.to_vec();
        out.extend_from_slice(&self.pay_multiplier.to_bits().to_le_bytes());
        out.push(u8::from(self.passengers_react));
        out
    }

    fn from_bytes(raw: &[u8]) -> Option<Self> {
        let (multiplier, react) = raw.strip_prefix(Self::MAGIC)?.split_first_chunk::<8>()?;
        let &[react] = react else {
            return None;
        };
        let pay_multiplier = Pay::clamp_multiplier(f64::from_bits(u64::from_le_bytes(*multiplier)));
        Some(Self { pay_multiplier, passengers_react: react != 0 })
    }
}

impl Default for LuserSettings {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for Progress {
    fn default() -> Self {
        Self::new()
    }
}

impl Progress {
    pub const fn new() -> Self {
        Self {
            rounds_completed: [0; 5],
            pay_multiplier: 1.0,
            show_job_panel: true,
            luser: LuserSettings::new(),
        }
    }

    pub fn set_pay_multiplier(&mut self, value: f64) {
        self.pay_multiplier = Pay::clamp_multiplier(value);
    }

    /// What the pay of `job` is multiplied by: the setting of the app it is in.
    pub fn multiplier_for(&self, job: JobKind, has_luser: bool) -> f64 {
        let is_lusers = has_luser && matches!(job, JobKind::Taxi | JobKind::Food);
        if is_lusers { self.luser.pay_multiplier } else { self.pay_multiplier }
    }

    pub fn rounds(&self, job: JobKind) -> u32 {
        self.rounds_completed[job as usize]
    }

    /// Returns the level (`1..=10`) for `job` (levels up every 5 completed rounds).
    pub fn level(&self, job: JobKind) -> u8 {
        let earned = 1 + (self.rounds(job) / ROUNDS_PER_LEVEL);
        earned.min(u32::from(MAX_JOB_LEVEL)) as u8
    }

    /// Records one completed round for `job` and returns any level change.
    pub fn complete(&mut self, job: JobKind) -> LevelChange {
        let prev = self.level(job);
        self.rounds_completed[job as usize] = self.rounds_completed[job as usize].saturating_add(1);
        let new = self.level(job);
        LevelChange {
            previous_level: prev,
            new_level: new,
            total_rounds: self.rounds(job),
        }
    }

    pub fn save(
        &self,
        store: &SidecarStore,
        id: SaveIdentity,
        active_id: SaveIdentity,
    ) -> Result<(), StoreError> {
        let mut out = Vec::with_capacity(37);
        out.extend_from_slice(b"CARP0001");
        for r in self.rounds_completed {
            out.extend_from_slice(&r.to_le_bytes());
        }
        out.extend_from_slice(&self.pay_multiplier.to_bits().to_le_bytes());
        out.push(u8::from(self.show_job_panel));
        store.commit_named(id, active_id, ModNamespace::CareerGarage, "progress", &out)?;
        store.commit_named(id, active_id, ModNamespace::CareerGarage, LuserSettings::RECORD, &self.luser.to_bytes())
    }

    pub fn load(store: &SidecarStore, id: SaveIdentity) -> Result<Self, StoreError> {
        // Settings that cannot be read are no reason to lose the levels.
        let luser = store.load_named(id, ModNamespace::CareerGarage, LuserSettings::RECORD).ok().flatten();
        let luser = luser.and_then(|raw| LuserSettings::from_bytes(&raw)).unwrap_or_default();
        let Some(raw) = store.load_named(id, ModNamespace::CareerGarage, "progress")? else {
            return Ok(Self { luser, ..Self::new() });
        };
        if raw.len() != 37 || &raw[0..8] != b"CARP0001" {
            return Err(StoreError::CorruptRecord);
        }
        let mut rounds_completed = [0u32; 5];
        for (i, slot) in rounds_completed.iter_mut().enumerate() {
            let off = 8 + i * 4;
            *slot = u32::from_le_bytes(raw[off..off + 4].try_into().unwrap());
        }
        let mult_bits = u64::from_le_bytes(raw[28..36].try_into().unwrap());
        let pay_multiplier = Pay::clamp_multiplier(f64::from_bits(mult_bits));
        let show_job_panel = raw[36] != 0;
        Ok(Self {
            rounds_completed,
            pay_multiplier,
            show_job_panel,
            luser,
        })
    }
}
