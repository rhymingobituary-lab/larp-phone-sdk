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
    pub pay_multiplier: f64,
    pub show_job_panel: bool,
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
        }
    }

    pub fn set_pay_multiplier(&mut self, value: f64) {
        self.pay_multiplier = Pay::clamp_multiplier(value);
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
        store.commit_named(id, active_id, ModNamespace::CareerGarage, "progress", &out)
    }

    pub fn load(store: &SidecarStore, id: SaveIdentity) -> Result<Self, StoreError> {
        let Some(raw) = store.load_named(id, ModNamespace::CareerGarage, "progress")? else {
            return Ok(Self::new());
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
        })
    }
}
