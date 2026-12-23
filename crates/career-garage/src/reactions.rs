//! What a taxi's passenger makes of the ride: when there was a crash, and what they said about it.

/// Losing this much speed (m/s) at once is a crash: no brakes do that.
const CRASH_M_S: f32 = 5.0;
const AT_ONCE_MS: i32 = 200;
/// One crash is felt as several bumps.
const NEXT_CRASH_MS: i32 = 1_500;

#[derive(Debug, Clone, Default)]
pub struct CrashWatch {
    /// The speeds of the last moments, oldest first.
    recent: std::collections::VecDeque<(i32, f32)>,
    quiet_until_ms: i32,
}

impl CrashWatch {
    /// The speed before and after, if the taxi has just hit something.
    pub fn step(&mut self, speed: f32, now_ms: i32) -> Option<(f32, f32)> {
        self.recent.retain(|(at, _)| (0..=AT_ONCE_MS).contains(&now_ms.saturating_sub(*at)));
        let before = self.recent.iter().map(|(_, speed)| *speed).fold(speed, f32::max);
        self.recent.push_back((now_ms, speed));
        if before - speed < CRASH_M_S || now_ms < self.quiet_until_ms {
            return None;
        }
        self.quiet_until_ms = now_ms.saturating_add(NEXT_CRASH_MS);
        Some((before, speed))
    }
}

/// Names lines had in the last game, and some guesses, to put to the hashes this one gives.
const KNOWN_LINES: &[&str] = &[
    "GENERIC_SHOCKED", "GENERIC_SHOCKED_HIGH", "GENERIC_SHOCKED_MED", "GENERIC_FRIGHTENED_HIGH",
    "GENERIC_FRIGHTENED_MED", "GENERIC_CURSE_HIGH", "GENERIC_CURSE_MED", "GENERIC_INSULT_HIGH",
    "GENERIC_INSULT_MED", "GENERIC_FUCK_YOU", "GENERIC_WHATEVER", "GENERIC_WAR_CRY", "GENERIC_HI",
    "GENERIC_HOWS_IT_GOING", "GENERIC_THANKS", "GENERIC_BYE", "GENERIC_YES", "GENERIC_NO", "CRASH_GENERIC",
    "CRASH_CAR", "CRASH_CAR_DRIVEN", "CRASH_BIKE", "CAR_CRASH", "CAR_HIT_PED", "CAR_HIT_PED_DRIVEN",
    "CAR_HIT_BY_PLAYER", "PASSENGER_SHOCKED", "PASSENGER_SCARED", "BUMP", "DODGE", "FALL_BACK",
    "SCREAM_SHOCKED", "SCREAM_TERROR", "SCREAM_PANIC", "SCREAM_PANIC_SHORT", "TAXID_ARRIVE",
    "TAXID_BEGIN_JOURNEY", "TAXID_CHANGE_DEST", "TAXID_CLOSE_AS_POSS", "TAXID_GET_IN_EARLY",
    "TAXID_GET_OUT_EARLY", "TAXID_NO_MONEY", "TAXID_OUT_OF_RANGE", "TAXID_RUN_AWAY", "TAXID_SPEED_UP",
    "TAXID_TRASHED", "TAXID_WHERE_TO", "DRIVEN_CAR_CRASH", "OVER_THERE", "STEP_OUT", "UP_THERE", "WAIT",
    "WON_DISPUTE", "CHALLENGE_THREATEN", "PROVOKE_TRESPASS", "CHAT_STATE", "CHAT_RESP", "PED_RANT",
    "PHONE_CONV1_INTRO", "NICE_CAR", "SEE_WEIRDO", "GUN_BEG", "GUN_RUN", "GUN_COOL", "KILLED_ALL",
    "APOLOGY_NO_TROUBLE", "GENERIC_FRIGHTENED", "GENERIC_CURSE", "GENERIC_INSULT", "GENERIC_CHEER",
    "GENERIC_BUY", "GENERIC_DRINK", "GENERIC_EAT", "CRASH_BICYCLE", "CRASH_CYCLE", "CRASH_VAN", "CRASH_TRUCK",
    "CRASH_TAXI", "CAR_CRASH_DRIVEN", "VEHICLE_CRASH", "VEHICLE_HIT_PED", "VEHICLE_COLLISION", "VEHICLE_JACKED",
    "JACKED_CAR", "JACKED_GENERIC", "JACKING_GENERIC", "BEEN_JACKED", "PASSENGER_CRASH", "PASSENGER_HIT_PED",
    "BACKSEAT_DRIVER", "BLOCKED_VEHICLE", "BLOCKED_GENERIC", "BLOCKED_IN_PURSUIT", "DRIVEN_ERRATIC",
    "DRIVING_ERRATIC", "DRIVING_BAD", "DRIVING_FAST", "DRIVING_SLOW", "BAD_DRIVING", "FAST_DRIVING",
    "RECKLESS_DRIVING", "RECKLESS", "SCREAM_SCARED", "HIGH_FALL", "KNOCK_OVER_PED", "RUN_OVER_PED", "HIT_PED",
    "HIT_AND_RUN", "TAXI_HAIL", "TAXI_STEP_IN", "TAXI_STEP_OUT", "TAXI_BAIL", "TAXI_SUCCESS",
    "TAXI_CHANGE_DEST", "TAXI_NO_MONEY", "DYING_HELP", "DYING_MOAN", "DEATH_HIGH_SHORT", "DEATH_HIGH_LONG",
    "PLEAD", "COWER", "CALL_COPS", "SHOUT_PERV_AT_WOMAN", "CHALLENGE_ACCEPTED_GENERIC", "PROVOKE_GENERIC",
    "PROVOKE_STARING", "FIGHT", "FIGHT_RUN", "SHOT_IN_LEG", "SPOT_VEHICLE", "HORN", "HORN_RESPONSE", "ROLLOVER",
    "ROLLED_OVER", "UPSET", "WHOA", "WOAH", "NEAR_MISS", "VEHICLE_NEAR_MISS", "VEHICLE_FLIPPED",
    "VEHICLE_ON_FIRE", "GET_OUT_CAR", "GET_OUT_OF_CAR", "EXIT_CAR", "LEAVE_CAR_FURY", "RELAX", "STOP_VEHICLE",
    "STOP_VEHICLE_BOAT", "STOP_ON_FOOT", "ARREST_PLAYER", "SURROUNDED", "THREATEN", "FLEE", "FLEEING", "PANIC",
    "HYSTERICAL", "HYSTERIA", "CAR_FLIPPED", "CAR_JACK", "CAR_JACKED", "STOP_THE_CAR", "SLOW_DOWN",
    "LET_ME_OUT", "WATCH_OUT", "LOOK_OUT", "WATCH_THE_ROAD",
];

/// The hash the game makes of a name.
fn hash(name: &str) -> u32 {
    let mut hash = name.bytes().fold(0u32, |hash, byte| {
        let hash = hash.wrapping_add(u32::from(byte.to_ascii_lowercase()));
        let hash = hash.wrapping_add(hash << 10);
        hash ^ (hash >> 6)
    });
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

/// What the line with this hash is called, if it is one of the known ones.
pub fn line_name(line: u32) -> Option<&'static str> {
    KNOWN_LINES.iter().copied().find(|name| hash(name) == line)
}
