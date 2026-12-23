//! BuckMe preferences, saved separately from property ownership.

use std::time::Duration;

pub const RECORD_NAME: &str = "settings";
const FORMAT_VERSION: u8 = 1;

#[repr(u8)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RaidTimer {
    Off,
    #[default]
    Ten,
    Twenty,
    Thirty,
    Forty,
    Fifty,
    Sixty,
}

impl RaidTimer {
    const ORDER: [Self; 7] = [
        Self::Off,
        Self::Ten,
        Self::Twenty,
        Self::Thirty,
        Self::Forty,
        Self::Fifty,
        Self::Sixty,
    ];

    pub const fn next(self) -> Self {
        Self::ORDER[(self as usize + 1) % Self::ORDER.len()]
    }

    pub const fn minutes(self) -> Option<u8> {
        match self {
            Self::Off => None,
            _ => Some(self as u8 * 10),
        }
    }

    pub fn response_window(self) -> Option<Duration> {
        self.minutes()
            .map(|minutes| Duration::from_secs(u64::from(minutes) * 60))
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RaidDifficulty {
    #[default]
    Base,
    Medium,
    Hard,
    VeryHard,
}

impl RaidDifficulty {
    const ORDER: [Self; 4] = [Self::Base, Self::Medium, Self::Hard, Self::VeryHard];

    pub const fn next(self) -> Self {
        Self::ORDER[(self as usize + 1) % Self::ORDER.len()]
    }

    pub const fn raiders(self) -> u8 {
        2 * (self as u8 + 1)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Base => "Base",
            Self::Medium => "Medium",
            Self::Hard => "Hard",
            Self::VeryHard => "Very Hard",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaidSettings {
    pub timer: RaidTimer,
    pub difficulty: RaidDifficulty,
}

impl Default for RaidSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl RaidSettings {
    pub const DEFAULT: Self = Self {
        timer: RaidTimer::Ten,
        difficulty: RaidDifficulty::Base,
    };
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RentModifier {
    Half,
    ThreeQuarters,
    #[default]
    Standard,
    OneAndQuarter,
    OneAndHalf,
}

impl RentModifier {
    const ORDER: [Self; 5] = [
        Self::Half,
        Self::ThreeQuarters,
        Self::Standard,
        Self::OneAndQuarter,
        Self::OneAndHalf,
    ];

    pub const fn next(self) -> Self {
        Self::ORDER[(self as usize + 1) % Self::ORDER.len()]
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Half => "0.5×",
            Self::ThreeQuarters => "0.75×",
            Self::Standard => "1×",
            Self::OneAndQuarter => "1.25×",
            Self::OneAndHalf => "1.5×",
        }
    }

    /// Scales future daily payouts, rounded down to whole dollars.
    pub fn apply(self, standard_rent: u64) -> u64 {
        let percent = 50 + 25 * self as u128;
        u64::try_from(u128::from(standard_rent) * percent / 100).unwrap_or(u64::MAX)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppSettings {
    pub raids: RaidSettings,
    pub rent_modifier: RentModifier,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl AppSettings {
    pub const DEFAULT: Self = Self {
        raids: RaidSettings::DEFAULT,
        rent_modifier: RentModifier::Standard,
    };

    pub const fn encode(self) -> [u8; 4] {
        [
            FORMAT_VERSION,
            self.raids.timer as u8,
            self.raids.difficulty as u8,
            self.rent_modifier as u8,
        ]
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let [FORMAT_VERSION, timer, difficulty, modifier] = *bytes else {
            return None;
        };
        Some(Self {
            raids: RaidSettings {
                timer: *RaidTimer::ORDER.get(usize::from(timer))?,
                difficulty: *RaidDifficulty::ORDER.get(usize::from(difficulty))?,
            },
            rent_modifier: *RentModifier::ORDER.get(usize::from(modifier))?,
        })
    }
}
