//! Six-category police response configuration (default: `gang_spots = 360`, others vanilla).
//! Derived from an offline port of Police Response Time (GPL-3.0-or-later).

use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Category {
    Petty,
    Store,
    Jewelry,
    Vehicle,
    Gang,
    Heist,
}

impl Category {
    const fn index(self) -> usize {
        match self {
            Self::Petty => 0,
            Self::Store => 1,
            Self::Jewelry => 2,
            Self::Vehicle => 3,
            Self::Gang => 4,
            Self::Heist => 5,
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key {
            "petty_crime" => Some(Self::Petty),
            "common_stores" => Some(Self::Store),
            "jewelry_pawn" => Some(Self::Jewelry),
            "grand_theft_auto" => Some(Self::Vehicle),
            "gang_spots" => Some(Self::Gang),
            "higher_end_heists" => Some(Self::Heist),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    delays: [Option<u32>; 6],
    pub debug_cue: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigError {
    pub line: usize,
    pub reason: &'static str,
}

impl Default for Config {
    fn default() -> Self {
        let mut delays = [None; 6];
        delays[Category::Gang.index()] = Some(360);
        Self {
            delays,
            debug_cue: false,
        }
    }
}

impl Config {
    pub fn vanilla() -> Self {
        Self {
            delays: [None; 6],
            debug_cue: false,
        }
    }

    /// Invalid configuration always fails open to vanilla dispatch timing.
    pub fn parse_or_vanilla(input: &str) -> Self {
        Self::parse(input).unwrap_or_else(|_| Self::vanilla())
    }

    pub fn delay_for(&self, category: Category) -> Option<u32> {
        self.delays[category.index()]
    }

    pub fn parse(input: &str) -> Result<Self, ConfigError> {
        let mut config = Self::default();
        let mut seen = HashSet::new();
        for (idx, raw) in input.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line.split_once('=').ok_or(ConfigError {
                line: idx + 1,
                reason: "expected key=value",
            })?;
            let key = key.trim();
            let value = value.trim();
            if !seen.insert(key.to_owned()) {
                return Err(ConfigError {
                    line: idx + 1,
                    reason: "duplicate key",
                });
            }
            if key == "debug_cue" {
                config.debug_cue = match value {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(ConfigError {
                            line: idx + 1,
                            reason: "expected true or false",
                        })
                    }
                };
            } else {
                let category = Category::from_key(key).ok_or(ConfigError {
                    line: idx + 1,
                    reason: "unknown key",
                })?;
                config.delays[category.index()] = if value == "vanilla" {
                    None
                } else {
                    let n = value.parse::<u32>().map_err(|_| ConfigError {
                        line: idx + 1,
                        reason: "expected 1..600 or vanilla",
                    })?;
                    if n == 0 || n > 600 {
                        return Err(ConfigError {
                            line: idx + 1,
                            reason: "delay must be 1..600 seconds",
                        });
                    }
                    Some(n)
                };
            }
        }
        Ok(config)
    }
}
