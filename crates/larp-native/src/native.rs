//! Checked GTA VI 1.0.2.1 native catalog, argument packing, and script-context-only invoker.
//!
//! All native handlers use 32-byte aligned argument (`[u64; 32]`) and result (`[u64; 16]`,
//! 128-byte) scratch buffers to satisfy AVX2 `vmovaps`/`vmovups` writes observed in GTA VI
//! 1.0.2.1 native handlers (documented in `docs/abi-audit.md` and `THIRD-PARTY.md`).

use std::collections::HashMap;

use crate::image::GameImage;

/// Maximum number of 64-bit native argument slots supported by GTA VI 1.0.2.1.
pub const MAX_NATIVE_ARGS: usize = 32;

/// Number of 64-bit result scratch slots (128 bytes total) to safely accommodate struct
/// returns written via AVX2 vector stores.
pub const RESULT_SCRATCH_QWORDS: usize = 16;

/// Verified 1.0.2.1 native hashes used by the mods.
pub mod hashes {
    pub const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
    pub const IS_PLAYER_CONTROL_ON: u64 = 0xBF30_72E0_CFFA_E89E;
    pub const IS_PLAYER_PLAYING: u64 = 0x9355_1A73_4004_CA67;
    pub const IS_PLAYER_DEAD: u64 = 0x9867_0C68_D163_C034;
    pub const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
    pub const SET_ENTITY_COORDS: u64 = 0xF9F5_FD94_F97B_C258;
    pub const GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
    pub const GET_ENTITY_MODEL: u64 = 0x6DEF_2C9A_2589_560C;
    pub const GET_ENTITY_SPEED: u64 = 0x5ACC_207E_0494_5AEF;
    pub const GET_GAME_TIMER: u64 = 0x582C_0998_B098_1713;
    pub const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
    pub const GET_CLOCK_MINUTES: u64 = 0x47DC_2440_B1E9_DDCE;
    pub const IS_MODEL_VALID: u64 = 0xF848_F103_C6D3_7271;
    pub const IS_MODEL_A_VEHICLE: u64 = 0xD218_24F5_CAB0_9D98;
    pub const HAS_MODEL_LOADED: u64 = 0x622A_2E49_ED7C_4747;
    pub const REQUEST_MODEL: u64 = 0x9DB9_03CF_05D7_01C5;
    pub const SET_MODEL_AS_NO_LONGER_NEEDED: u64 = 0xD742_B065_B526_9106;
    pub const GET_CLOSEST_VEHICLE: u64 = 0xC9BA_E7E4_AD0B_A2FC;
    pub const CREATE_VEHICLE_FROM_SETUP_ASYNC: u64 = 0xE964_9529_58DE_F7B3;
    pub const BLIP_ADD_FOR_COORDS: u64 = 0x0969_2FFD_AAB2_62AC;
    pub const REMOVE_BLIP: u64 = 0xB855_5AB5_0D3C_3625;
    pub const SET_BLIP_SPRITE: u64 = 0xF812_ADA3_8B08_B2CD;
    pub const BLIP_OVERRIDE_COLOUR: u64 = 0xB812_2E32_2D15_FD34;
    pub const SET_NEW_WAYPOINT_AT_COORD: u64 = 0x43D5_F41A_ED04_7FF0;
    pub const INIT_SCRIPTED_GPS_ROUTE_PARAMS: u64 = 0x899A_7A8A_EDA4_3CE7;
    pub const START_SCRIPTED_GPS_ROUTE: u64 = 0x4099_BB3C_F947_ADCE;
    pub const STOP_ROUTE_IN_GPS_SLOT: u64 = 0xFD65_655F_BAC6_75BE;
    pub const SET_CURR_WEATHER_STATE: u64 = 0x5E21_92A2_05C1_C357;
    pub const CLEAR_OVERRIDE_WEATHER: u64 = 0x9001_C33C_7F5C_670E;
    pub const CLEAR_WEATHER_TYPE_PERSIST: u64 = 0xECE1_B516_27A2_01A3;
    pub const SET_WEATHER_TYPE_FROZEN: u64 = 0x247E_EB50_28B5_3208;
    pub const CLEAR_PLAYER_WANTED_LEVEL: u64 = 0x6D73_8559_B1B4_6693;
    pub const GET_PLAYER_WANTED_LEVEL: u64 = 0xF674_0262_543A_CD06;
    pub const GET_CURRENT_MOD_ITEM_IN_SLOT_ON_VEHICLE: u64 = 0x5F92_5840_40AF_FA8B;
    pub const SET_TAXI_LIGHTS: u64 = 0x79C3_A6DD_968D_5E7B;
    pub const IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
    pub const GET_VEHICLE_PED_IS_IN: u64 = 0xE5D1_5782_9F6B_52FE;
    pub const SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER: u64 = 0x12C6_863A_44A5_C057;
    pub const SET_VEHICLE_IS_STOLEN: u64 = 0x200D_A365_93CD_037E;
    pub const SET_VEHICLE_TRACKED_FOR_PLAYER: u64 = 0x965B_AB90_1B3D_392E;
    pub const GET_CLOSEST_VEHICLE_NODE_WITH_HEADING: u64 = 0x34DB_CCAB_DC30_02B3;
    pub const SET_ENTITY_AS_MISSION_ENTITY: u64 = 0xF7D1_A791_23E6_3D77;
    pub const SET_ENTITY_AS_NO_LONGER_NEEDED: u64 = 0xE9D4_698B_B68E_2D07;
    pub const GET_CLOCK_DAY_OF_MONTH: u64 = 0x3ABB_7F5A_20D0_2869;
    pub const GET_CLOCK_MONTH: u64 = 0x8615_4E53_D2BB_1703;
    pub const GET_CLOCK_YEAR: u64 = 0x73B5_B745_1EC9_235D;
    pub const GET_PED_NEARBY_PEDS: u64 = 0x8173_B594_DC07_0A03;
    pub const GET_INTERIOR_AT_COORDS: u64 = 0xA3B9_6F8F_322C_9361;
    pub const GET_INTERIOR_FROM_ENTITY: u64 = 0xA89B_909E_4BE8_9767;
    /// Next to `SET_ENTITY_VISIBLE`; VISE calls both for people it has just made.
    pub const SET_ENTITY_VISIBLE_REAL: u64 = 0x7CD0_27BC_1586_0A21;
    /// With 4, objects only: it does not look at vehicles.
    pub const IS_ANY_ENTITY_NEAR_POINT: u64 = 0x059C_049A_71EF_20F0;
    pub const SET_ENTITY_LOD_DIST: u64 = 0x5837_8840_A04B_F80F;
    pub const SET_ENTITY_LOAD_COLLISION_FLAG: u64 = 0x12B7_F8D1_6461_1CE5;
    pub const PLACE_ENTITY_ON_GROUND: u64 = 0x6188_D2D6_6A78_6EC4;
    /// Hash of the name of the last line someone said, 0 if none.
    pub const GET_LAST_PLAYED_SPEECH_FOR_PED: u64 = 0x8979_9669_9400_483D;
    pub const SET_VEHICLE_IS_WANTED: u64 = 0x61DE_A2C9_752A_9062;
    pub const DISCARD_CRIMES_OF_PED: u64 = 0x26C0_FED0_9E46_7C98;
    pub const END_LAW_RESPONSE_FOR_PED: u64 = 0x9016_459C_981F_F906;
    /// Wipes what these police (0: the local ones) know of a ped: looks, face, weapon.
    pub const CLEAR_PED_LAW_JURISDICTION: u64 = 0x0E31_A388_B191_3533;
    pub const CLEAR_CRIME_RECORD_FOR_PED: u64 = 0xDE5E_897C_7604_1647;
    pub const GET_RECOGNITION_STATE_FOR_PED_APPEARANCE: u64 = 0x1386_2361_F7FD_A81F;
    pub const GET_RECOGNITION_STATE_FOR_PED_IDENTITY: u64 = 0xB436_A07F_7A99_227E;
    pub const GET_RECOGNITION_STATE_FOR_PED_VEHICLE: u64 = 0x030E_16E5_AB6D_70F9;
    pub const GET_LAW_FACTION_OF_PED: u64 = 0x9AB9_EA8A_6F08_65EC;
    pub const ABSOLVE_PED_FROM_WITNESSES: u64 = 0x18C6_0475_1D80_CE34;
    pub const ABSOLVE_PED_WITNESS_RECORDS: u64 = 0x765E_EACC_6CBC_DD50;
    pub const RESET_ENTITY_LAW_RECORDS_FOR_FACTION: u64 = 0x2664_1DC3_3E7A_3E2C;
    pub const GET_EVASION_STATE_FOR_PED: u64 = 0x336F_F3B1_61B9_577A;
    pub const GET_WANTED_INCIDENT_FOR_PED: u64 = 0xC608_3B9E_AAA4_6238;
    pub const GET_WANTED_INCIDENT_INFO: u64 = 0x0D1C_6CB3_3404_B6AE;
    pub const IS_INCIDENT_VALID: u64 = 0x2BED_DB95_C60D_4E45;
    pub const DELETE_INCIDENT: u64 = 0x9551_F511_A302_F0F2;
    pub const SET_PLAYER_WANTED_LEVEL: u64 = 0x88C9_7E5E_37D8_2C5F;
    pub const GET_NUM_LAW_PURSUERS: u64 = 0x6CD3_654A_4EA3_2D06;
    pub const GET_WANTED_SCORE: u64 = 0xB7E0_9B74_22A0_29FE;
    pub const GET_MODEL_DIMENSIONS: u64 = 0x2FAB_5818_2347_222A;
    pub const IS_THIS_MODEL_A_HELI: u64 = 0x6241_EB3F_464A_92E9;
    pub const IS_THIS_MODEL_A_PLANE: u64 = 0x5350_7852_9427_C5E3;
    pub const IS_THIS_MODEL_A_TRAIN: u64 = 0x3E12_0E8B_03F7_3707;
    pub const IS_THIS_MODEL_A_BOAT: u64 = 0xA48B_C4EA_8663_0383;
    pub const GET_WATER_HEIGHT_NO_WAVES: u64 = 0x5D9D_3FC0_230C_96F5;
    pub const GET_PED_NEARBY_VEHICLES: u64 = 0x05DE_F27D_3007_9634;
    pub const GET_POSITION_BY_SIDE_OF_ROAD: u64 = 0x737F_F61B_E90B_904E;
    pub const IS_POINT_ON_ROAD: u64 = 0x03AC_94F6_EDA4_0B54;
    pub const GET_SAFE_COORD_FOR_PED: u64 = 0x75BE_6635_49E3_7178;
    pub const WOULD_ENTITY_BE_OCCLUDED: u64 = 0x6C00_D67E_CAB9_054D;
    pub const CREATE_PED_OUTFIT_VARIANT: u64 = 0x84FA_C91E_D5FE_7B56;
    pub const IS_PED_IN_VEHICLE: u64 = 0xD864_4624_5C11_B5F8;
    pub const SET_BLOCKING_OF_NON_TEMPORARY_EVENTS: u64 = 0x9268_240B_6075_56B2;
    pub const TASK_ENTER_VEHICLE: u64 = 0xB92F_6357_3DF1_AF55;
    pub const TASK_LEAVE_VEHICLE: u64 = 0x5B6F_41FD_2C24_319E;
    pub const TASK_STAND_STILL: u64 = 0x126C_E6A6_6E64_1EC1;
    pub const TASK_WANDER_STANDARD: u64 = 0xD8B0_95E4_4463_1F88;
    pub const TASK_WARP_PED_INTO_VEHICLE: u64 = 0xEE3A_097B_6582_F6EB;
    pub const IS_VEHICLE_SEAT_FREE: u64 = 0x355B_131B_1FAD_3E4E;
    pub const SET_VEHICLE_MOD_ADD: u64 = 0xF8D9_720A_B963_3C40;
    pub const APPLY_VEHICLE_PRESET_BY_HASH: u64 = 0x6641_A3E9_5C5A_9BCF;
    pub const SET_ENTITY_VISIBLE: u64 = 0x37B2_7ED0_E86B_4B03;
    pub const SET_ENTITY_ALPHA: u64 = 0xE261_8458_F208_96D4;
}

/// 16-byte GTA VI 1.0.2.1 entity handle (2 qword slots in `Gta6NativeCallCtx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct EntityHandle(pub [u64; 2]);

impl EntityHandle {
    pub const ZERO: Self = Self([0, 0]);

    pub const fn is_valid(self) -> bool {
        self.0[0] != 0 || self.0[1] != 0
    }
}

/// Typed argument or return value for checked native calls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NativeValue {
    Void,
    Int(i32),
    Uint(u32),
    Float(f32),
    Bool(bool),
    /// 16-byte GTA VI 1.0.2.1 entity handle (occupies 2 qword slots).
    Handle(EntityHandle),
    Hash(u32),
    /// 16-byte packed GTA VI 1.0.2.1 Vec3 (occupies 2 qword slots: `[x|y, z|0]`).
    Vec3([f32; 3]),
    U64(u64),
}

impl NativeValue {
    /// Returns the number of 64-bit native argument slots occupied by this value.
    pub const fn slot_count(&self) -> usize {
        match self {
            Self::Void => 0,
            Self::Handle(_) | Self::Vec3(_) => 2,
            _ => 1,
        }
    }

    /// Encodes this value into `out` starting at `cursor`, returning the updated cursor.
    pub fn pack_into(&self, out: &mut [u64; MAX_NATIVE_ARGS], cursor: usize) -> Result<usize, NativeError> {
        let slots = self.slot_count();
        if cursor.saturating_add(slots) > MAX_NATIVE_ARGS {
            return Err(NativeError::TooManyArgs(cursor.saturating_add(slots)));
        }
        match *self {
            Self::Void => Ok(cursor),
            Self::Int(v) => {
                out[cursor] = (v as u32) as u64;
                Ok(cursor + 1)
            }
            Self::Uint(v) => {
                out[cursor] = v as u64;
                Ok(cursor + 1)
            }
            Self::Float(v) => {
                out[cursor] = v.to_bits() as u64;
                Ok(cursor + 1)
            }
            Self::Bool(v) => {
                out[cursor] = u64::from(v);
                Ok(cursor + 1)
            }
            Self::Handle(EntityHandle([lo, hi])) => {
                out[cursor] = lo;
                out[cursor + 1] = hi;
                Ok(cursor + 2)
            }
            Self::Hash(v) => {
                out[cursor] = v as u64;
                Ok(cursor + 1)
            }
            Self::Vec3([x, y, z]) => {
                out[cursor] = (x.to_bits() as u64) | ((y.to_bits() as u64) << 32);
                out[cursor + 1] = z.to_bits() as u64;
                Ok(cursor + 2)
            }
            Self::U64(v) => {
                out[cursor] = v;
                Ok(cursor + 1)
            }
        }
    }
}

/// Return decoding shape expected for a native specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnKind {
    Void,
    Int,
    Uint,
    Float,
    Bool,
    Handle,
    Hash,
    Vec3,
    U64,
}

impl ReturnKind {
    /// Decodes a raw aligned result buffer produced by a native handler.
    pub fn decode(&self, res: &[u64; RESULT_SCRATCH_QWORDS]) -> NativeValue {
        match self {
            Self::Void => NativeValue::Void,
            Self::Int => NativeValue::Int((res[0] & 0xFFFF_FFFF) as u32 as i32),
            Self::Uint => NativeValue::Uint((res[0] & 0xFFFF_FFFF) as u32),
            Self::Float => NativeValue::Float(f32::from_bits((res[0] & 0xFFFF_FFFF) as u32)),
            Self::Bool => NativeValue::Bool((res[0] & 0xFF) != 0),
            Self::Handle => NativeValue::Handle(EntityHandle([res[0], res[1]])),
            Self::Hash => NativeValue::Hash((res[0] & 0xFFFF_FFFF) as u32),
            Self::Vec3 => NativeValue::Vec3([
                f32::from_bits((res[0] & 0xFFFF_FFFF) as u32),
                f32::from_bits((res[0] >> 32) as u32),
                f32::from_bits((res[1] & 0xFFFF_FFFF) as u32),
            ]),
            Self::U64 => NativeValue::U64(res[0]),
        }
    }
}

/// Errors returned by checked native lookup or invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeError {
    UnknownHash(u64),
    WrongArgCount { expected: usize, actual: usize },
    TooManyArgs(usize),
    SignatureMismatch { hash: u64, rva: u32 },
    NotInScriptContext,
    ImageUnbound,
    HandlerFaulted,
    UnsupportedPlatform,
}

/// Verified build specification for one GTA VI 1.0.2.1 native handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSpec {
    pub hash: u64,
    pub name: &'static str,
    pub rva: u32,
    pub expected_prologue: &'static [u8],
    pub arg_slots: usize,
    pub return_kind: ReturnKind,
}

/// Exact GTA VI 1.0.2.1 native call context layout expected by game handlers.
#[repr(C)]
#[derive(Debug)]
pub struct Gta6NativeCallCtx {
    pub args: *mut u64,
    pub result: *mut u64,
    pub arg_count: i32,
    pub reserved: i32,
}

/// 32-byte aligned argument buffer for AVX2-safe native invocation.
#[repr(C, align(32))]
pub struct AlignedArgs(pub [u64; MAX_NATIVE_ARGS]);

/// 32-byte aligned 128-byte result buffer for AVX2-safe native invocation.
#[repr(C, align(32))]
pub struct AlignedResult(pub [u64; RESULT_SCRATCH_QWORDS]);

/// Function pointer type of a GTA VI 1.0.2.1 native handler.
pub type NativeHandlerFn = unsafe extern "C" fn(*mut Gta6NativeCallCtx);

/// Verified 1.0.2.1 native specifications used by the mods.
/// Every RVA and 8-byte prologue below was verified against local `game_scarlett_master.exe`
/// (SHA-256 `e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993`).
pub const DEALERSHIP_SLICE_NATIVES: &[NativeSpec] = &[
    NativeSpec {
        hash: hashes::PLAYER_PED_ID,
        name: "PLAYER::PLAYER_PED_ID",
        rva: 0x0450_4480,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83],
        arg_slots: 0,
        return_kind: ReturnKind::Handle,
    },
    NativeSpec {
        hash: hashes::IS_PLAYER_CONTROL_ON,
        name: "PLAYER::IS_PLAYER_CONTROL_ON",
        rva: 0x0450_3000,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_PLAYER_PLAYING,
        name: "PLAYER::IS_PLAYER_PLAYING",
        rva: 0x0450_3310,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_PLAYER_DEAD,
        name: "PLAYER::IS_PLAYER_DEAD",
        rva: 0x0450_3060,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::GET_ENTITY_COORDS,
        name: "ENTITY::GET_ENTITY_COORDS",
        rva: 0x03C0_9D00,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x83],
        arg_slots: 3, // 16-byte Handle (2) + bool alive (1)
        return_kind: ReturnKind::Vec3,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_COORDS,
        name: "ENTITY::SET_ENTITY_COORDS",
        rva: 0x03C1_3760,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x68, 0x83, 0x79],
        arg_slots: 9, // Handle (2) + Vec3 (2) + 4 bools (4) + f32 (1)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_ENTITY_HEADING,
        name: "ENTITY::GET_ENTITY_HEADING",
        rva: 0x03C0_9ED0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10],
        arg_slots: 2, // 16-byte Handle
        return_kind: ReturnKind::Float,
    },
    NativeSpec {
        hash: hashes::GET_ENTITY_MODEL,
        name: "ENTITY::GET_ENTITY_MODEL",
        rva: 0x03C0_A460,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 2, // 16-byte Handle
        return_kind: ReturnKind::U64, // 64-bit MurmurHash3 model key
    },
    NativeSpec {
        hash: hashes::GET_ENTITY_SPEED,
        name: "ENTITY::GET_ENTITY_SPEED",
        rva: 0x03C0_A900,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 2, // 16-byte Handle
        return_kind: ReturnKind::Float,
    },
    NativeSpec {
        hash: hashes::GET_GAME_TIMER,
        name: "MISC::GET_GAME_TIMER",
        rva: 0x03E8_5810,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10],
        arg_slots: 0,
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_CLOCK_HOURS,
        name: "CLOCK::GET_CLOCK_HOURS",
        rva: 0x03CD_0E10,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 0,
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_CLOCK_MINUTES,
        name: "CLOCK::GET_CLOCK_MINUTES",
        rva: 0x03CD_0E60,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 0,
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::IS_MODEL_VALID,
        name: "STREAMING::IS_MODEL_VALID",
        rva: 0x0445_F9B0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_MODEL_A_VEHICLE,
        name: "STREAMING::IS_MODEL_A_VEHICLE",
        rva: 0x0446_0540,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::HAS_MODEL_LOADED,
        name: "STREAMING::HAS_MODEL_LOADED",
        rva: 0x0446_95E0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::REQUEST_MODEL,
        name: "STREAMING::REQUEST_MODEL",
        rva: 0x0446_1060,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1, // u64 model hash
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_MODEL_AS_NO_LONGER_NEEDED,
        name: "STREAMING::SET_MODEL_AS_NO_LONGER_NEEDED",
        rva: 0x0446_0770,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_CLOSEST_VEHICLE,
        name: "VEHICLE::GET_CLOSEST_VEHICLE",
        rva: 0x04A8_24C0,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x50, 0x83],
        arg_slots: 5, // packed Vec3 (2) + f32 radius (1) + u64 model (1) + i32 flags (1)
        return_kind: ReturnKind::Handle,
    },
    NativeSpec {
        hash: hashes::CREATE_VEHICLE_FROM_SETUP_ASYNC,
        name: "VEHICLE::_CREATE_VEHICLE_FROM_SETUP_ASYNC",
        rva: 0x04A8_0260,
        expected_prologue: &[0x56, 0x57, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00],
        arg_slots: 4,
        return_kind: ReturnKind::U64,
    },
    NativeSpec {
        hash: hashes::BLIP_ADD_FOR_COORDS,
        name: "MAP::BLIP_ADD_FOR_COORDS",
        rva: 0x044B_BFE0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 3, // u32 styleHash (1) + packed Vec3 (2)
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::REMOVE_BLIP,
        name: "MAP::REMOVE_BLIP",
        rva: 0x044C_2080,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_BLIP_SPRITE,
        name: "MAP::SET_BLIP_SPRITE",
        rva: 0x044C_29C0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 3,
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::BLIP_OVERRIDE_COLOUR,
        name: "MAP::_BLIP_OVERRIDE_COLOUR",
        rva: 0x044B_C410,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 3, // i32 blip, bool enable, u32 colourHash
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::SET_NEW_WAYPOINT_AT_COORD,
        name: "HUD::_SET_NEW_WAYPOINT_AT_COORD",
        rva: 0x044C_3730,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 4, // UNPACKED f32 x, f32 y, f32 z, i32 flags (NOT packed Vec3!)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::INIT_SCRIPTED_GPS_ROUTE_PARAMS,
        name: "PATH::_INIT_SCRIPTED_GPS_ROUTE_PARAMS",
        rva: 0x03C0_D550,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1, // u64 pointer to cell containing params pointer
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::START_SCRIPTED_GPS_ROUTE,
        name: "PATH::_START_SCRIPTED_GPS_ROUTE",
        rva: 0x03C1_7180,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1, // u64 pointer to cell containing params pointer
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::STOP_ROUTE_IN_GPS_SLOT,
        name: "PATH::_STOP_ROUTE_IN_GPS_SLOT",
        rva: 0x03C1_7590,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1, // i32 slot (0..=255)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_CURR_WEATHER_STATE,
        name: "MISC::SET_CURR_WEATHER_STATE",
        rva: 0x03E9_2010,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 4, // prev_hash(u32), next_hash(u32), blend(f32), frozen(bool)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::CLEAR_OVERRIDE_WEATHER,
        name: "MISC::CLEAR_OVERRIDE_WEATHER",
        rva: 0x03E8_30B0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10],
        arg_slots: 0,
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::CLEAR_WEATHER_TYPE_PERSIST,
        name: "MISC::CLEAR_WEATHER_TYPE_PERSIST",
        rva: 0x03E8_3470,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10],
        arg_slots: 0,
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_WEATHER_TYPE_FROZEN,
        name: "MISC::_SET_WEATHER_TYPE_FROZEN",
        rva: 0x03E9_1FC0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1,
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::CLEAR_PLAYER_WANTED_LEVEL,
        name: "PLAYER::CLEAR_PLAYER_WANTED_LEVEL",
        rva: 0x03E8_3400,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10],
        arg_slots: 2, // 16-byte Ped Handle
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_PLAYER_WANTED_LEVEL,
        name: "PLAYER::GET_PLAYER_WANTED_LEVEL",
        rva: 0x03E8_85A0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10],
        arg_slots: 2, // 16-byte Ped Handle
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_CURRENT_MOD_ITEM_IN_SLOT_ON_VEHICLE,
        name: "VEHICLE::_GET_CURRENT_MOD_ITEM_IN_SLOT_ON_VEHICLE",
        rva: 0x04A8_2780,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 3, // 16-byte Vehicle Handle (2) + u32 slotHash (1)
        return_kind: ReturnKind::Uint, // mod item hash; 0 = slot empty, u32::MAX = no such vehicle
    },
    NativeSpec {
        hash: hashes::SET_TAXI_LIGHTS,
        name: "VEHICLE::SET_TAXI_LIGHTS",
        rva: 0x04A9_1550,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 3, // 16-byte Vehicle Handle (2) + bool on (1)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::IS_PED_IN_ANY_VEHICLE,
        name: "PED::IS_PED_IN_ANY_VEHICLE",
        rva: 0x04BF_5E90,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 5, // 16-byte Ped Handle (2) + 3 bools (3)
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::GET_VEHICLE_PED_IS_IN,
        name: "PED::GET_VEHICLE_PED_IS_IN",
        rva: 0x04BF_5050,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 3, // 16-byte Ped Handle (2) + bool includeLastVehicle (1)
        return_kind: ReturnKind::Handle,
    },
    NativeSpec {
        hash: hashes::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER,
        name: "VEHICLE::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER",
        rva: 0x04A9_35A0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 3, // 16-byte Vehicle Handle (2) + bool owned (1)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_VEHICLE_IS_STOLEN,
        name: "VEHICLE::SET_VEHICLE_IS_STOLEN",
        rva: 0x04A9_3AF0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 3, // 16-byte Vehicle Handle (2) + bool stolen (1)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_VEHICLE_TRACKED_FOR_PLAYER,
        name: "VEHICLE::_SET_VEHICLE_TRACKED_FOR_PLAYER",
        rva: 0x04A9_4AF0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 3, // 16-byte Vehicle Handle (2) + bool tracked (1)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_CLOSEST_VEHICLE_NODE_WITH_HEADING,
        name: "PATH::GET_CLOSEST_VEHICLE_NODE_WITH_HEADING",
        rva: 0x0445_DBE0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 5, // packed Vec3 (2) + aligned outPos* (1) + f32* outHeadingRad (1) + i32 flags (1)
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_AS_MISSION_ENTITY,
        name: "ENTITY::SET_ENTITY_AS_MISSION_ENTITY",
        rva: 0x03C1_2F00,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 4, // 16-byte Entity Handle (2) + bool scriptHostObject (1) + bool grabFromOtherScript (1)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_CLOCK_DAY_OF_MONTH,
        name: "CLOCK::GET_CLOCK_DAY_OF_MONTH",
        rva: 0x03CD_0D70,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 0,
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_CLOCK_MONTH,
        name: "CLOCK::GET_CLOCK_MONTH",
        rva: 0x03CD_0EB0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 0, // returns 0..=11
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_CLOCK_YEAR,
        name: "CLOCK::GET_CLOCK_YEAR",
        rva: 0x03CD_0F50,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 0,
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_AS_NO_LONGER_NEEDED,
        name: "ENTITY::SET_ENTITY_AS_NO_LONGER_NEEDED",
        rva: 0x03C1_3010,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79],
        arg_slots: 1, // pointer to a 16-byte Handle
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_INTERIOR_AT_COORDS,
        name: "INTERIOR::GET_INTERIOR_AT_COORDS",
        rva: 0x03E8_5D40,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3B, 0x48],
        arg_slots: 2, // Vec3; answers 0 where there is none
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_INTERIOR_FROM_ENTITY,
        name: "INTERIOR::GET_INTERIOR_FROM_ENTITY",
        rva: 0x03E8_5E00,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3B, 0x48],
        arg_slots: 2, // entity (2); answers 0 outdoors
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_VISIBLE_REAL,
        name: "ENTITY::_ENSURE_ENTITY_IS_HIGH_PRIORITY",
        rva: 0x03C0_8000,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x41, 0x48],
        arg_slots: 4, // entity (2) + two bools
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::IS_ANY_ENTITY_NEAR_POINT,
        name: "ENTITY::_IS_ANY_ENTITY_NEAR_POINT",
        rva: 0x03C0_D6A0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x44],
        arg_slots: 4, // i32 kinds + Vec3 (2) + f32 radius
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_LOD_DIST,
        name: "ENTITY::SET_ENTITY_LOD_DIST",
        rva: 0x03C1_4660,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35, 0x48],
        arg_slots: 3, // entity (2) + i32 metres
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_LOAD_COLLISION_FLAG,
        name: "ENTITY::SET_ENTITY_LOAD_COLLISION_FLAG",
        rva: 0x03C1_4600,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x39, 0x48],
        arg_slots: 3, // entity (2) + bool
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::PLACE_ENTITY_ON_GROUND,
        name: "ENTITY::PLACE_ENTITY_ON_GROUND_PROPERLY",
        rva: 0x03C0_FBB0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x5F, 0x48],
        arg_slots: 3, // entity (2) + bool
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::GET_LAST_PLAYED_SPEECH_FOR_PED,
        name: "AUDIO::_GET_LAST_PLAYED_SPEECH_FOR_PED",
        rva: 0x04BF_44A0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x55, 0x48, 0x8D],
        arg_slots: 2, // ped
        return_kind: ReturnKind::Uint,
    },
    NativeSpec {
        hash: hashes::SET_VEHICLE_IS_WANTED,
        name: "VEHICLE::SET_VEHICLE_IS_WANTED",
        rva: 0x03C1_ABA0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x39, 0x48],
        arg_slots: 3, // vehicle (2) + bool
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::DISCARD_CRIMES_OF_PED,
        name: "LAW::_DISCARD_CRIMES_OF_PED",
        rva: 0x03E8_3C20,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x4C, 0x48, 0x8D],
        arg_slots: 2, // ped
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::END_LAW_RESPONSE_FOR_PED,
        name: "LAW::_END_LAW_RESPONSE_FOR_PED",
        rva: 0x03E8_24F0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x4C, 0x48, 0x8D],
        arg_slots: 2, // ped
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::CLEAR_PED_LAW_JURISDICTION,
        name: "LAW::_CLEAR_PED_LAW_JURISDICTION",
        rva: 0x03E8_31F0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x51, 0x48, 0x8D],
        arg_slots: 3, // ped (2) + police
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::CLEAR_CRIME_RECORD_FOR_PED,
        name: "LAW::_CLEAR_CRIME_RECORD_FOR_PED",
        rva: 0x03E8_2FA0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x54, 0x48, 0x8D],
        arg_slots: 3, // ped (2) + which of the two records
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_RECOGNITION_STATE_FOR_PED_APPEARANCE,
        name: "LAW::_GET_RECOGNITION_STATE_FOR_PED_APPEARANCE",
        rva: 0x03E8_71C0,
        expected_prologue: &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89],
        arg_slots: 7, // ped (2) + police + three switches, with an unused slot after the first
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_RECOGNITION_STATE_FOR_PED_IDENTITY,
        name: "LAW::_GET_RECOGNITION_STATE_FOR_PED_IDENTITY",
        rva: 0x03E8_7270,
        expected_prologue: &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89],
        arg_slots: 7, // ped (2) + police + three switches, with an unused slot after the first
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_RECOGNITION_STATE_FOR_PED_VEHICLE,
        name: "LAW::_GET_RECOGNITION_STATE_FOR_PED_VEHICLE",
        rva: 0x03E8_7320,
        expected_prologue: &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89],
        arg_slots: 7, // ped (2) + police + three switches, with an unused slot after the first
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_LAW_FACTION_OF_PED,
        name: "LAW::_GET_LAW_FACTION_OF_PED",
        rva: 0x03C1_AC50,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x55, 0x48, 0x8D],
        arg_slots: 2, // ped
        return_kind: ReturnKind::Hash,
    },
    NativeSpec {
        hash: hashes::ABSOLVE_PED_FROM_WITNESSES,
        name: "LAW::_ABSOLVE_PED_FROM_WITNESSES",
        rva: 0x03C0_4150,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3D, 0x48],
        arg_slots: 4, // ped (2) + police + also those under them
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::ABSOLVE_PED_WITNESS_RECORDS,
        name: "LAW::_ABSOLVE_PED_WITNESS_RECORDS",
        rva: 0x03C0_41B0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x48, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x44, 0x48],
        arg_slots: 5, // ped (2) + police + of whom (2), nobody for all
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::RESET_ENTITY_LAW_RECORDS_FOR_FACTION,
        name: "LAW::_RESET_ENTITY_LAW_RECORDS_FOR_FACTION",
        rva: 0x03C1_B3A0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35, 0x48],
        arg_slots: 3, // ped (2) + police, and with them those under them
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_EVASION_STATE_FOR_PED,
        name: "LAW::_GET_EVASION_STATE_FOR_PED",
        rva: 0x03E8_5610,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x65],
        arg_slots: 4, // ped (2) + slot + also ended ones
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_WANTED_INCIDENT_FOR_PED,
        name: "LAW::_GET_WANTED_INCIDENT_FOR_PED",
        rva: 0x03E8_8160,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x65],
        arg_slots: 4, // ped (2) + police + also those of an unknown suspect
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_WANTED_INCIDENT_INFO,
        name: "LAW::_GET_WANTED_INCIDENT_INFO",
        rva: 0x03E8_81F0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3D, 0x48],
        arg_slots: 3, // case + pointer to 0x66 bytes + also those of an unknown suspect
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_INCIDENT_VALID,
        name: "MISC::IS_INCIDENT_VALID",
        rva: 0x03E8_BD90,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x38, 0x48],
        arg_slots: 2, // case + also that of an unknown suspect
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::DELETE_INCIDENT,
        name: "MISC::DELETE_INCIDENT",
        rva: 0x03E8_3AB0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x27, 0x48],
        arg_slots: 1, // case: looked up by number, so one that is gone is no harm
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_PLAYER_WANTED_LEVEL,
        name: "PLAYER::SET_PLAYER_WANTED_LEVEL",
        rva: 0x03E9_1DB0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x51, 0x48, 0x8D],
        arg_slots: 3, // ped (2) + level
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_NUM_LAW_PURSUERS,
        name: "LAW::_GET_NUM_LAW_PURSUERS",
        rva: 0x03E8_68C0,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x55, 0x48, 0x8D],
        arg_slots: 2, // ped
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_WANTED_SCORE,
        name: "LAW::GET_WANTED_SCORE",
        rva: 0x03E8_8620,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x55, 0x48, 0x8D],
        arg_slots: 2, // ped
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: hashes::GET_MODEL_DIMENSIONS,
        name: "MISC::GET_MODEL_DIMENSIONS",
        rva: 0x03E8_67B0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x30, 0x48],
        arg_slots: 3, // u64 model hash + two aligned Vec3 out: nothing is written for an unknown model
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::IS_THIS_MODEL_A_HELI,
        name: "VEHICLE::IS_THIS_MODEL_A_HELI",
        rva: 0x04A8_98A0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 1, // u64 model hash
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_THIS_MODEL_A_PLANE,
        name: "VEHICLE::IS_THIS_MODEL_A_PLANE",
        rva: 0x04A8_9960,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 1, // u64 model hash
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_THIS_MODEL_A_TRAIN,
        name: "VEHICLE::IS_THIS_MODEL_A_TRAIN",
        rva: 0x04A8_9A20,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 1, // u64 model hash
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_THIS_MODEL_A_BOAT,
        name: "VEHICLE::IS_THIS_MODEL_A_BOAT",
        rva: 0x04A8_97E0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 1, // u64 model hash
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::GET_WATER_HEIGHT_NO_WAVES,
        name: "WATER::GET_WATER_HEIGHT_NO_WAVES",
        rva: 0x04A8_7930,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x40, 0x48],
        arg_slots: 3, // Vec3 (2) + height out
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::GET_PED_NEARBY_VEHICLES,
        name: "PED::GET_PED_NEARBY_VEHICLES",
        rva: 0x04BC_B6A0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x36],
        arg_slots: 3, // ped (2) + u64 pointer that receives a script array
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_PED_NEARBY_PEDS,
        name: "PED::GET_PED_NEARBY_PEDS",
        rva: 0x04BC_B640,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79],
        arg_slots: 4, // Handle (2) + pointer to array pointer (1) + i32 (1)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::GET_POSITION_BY_SIDE_OF_ROAD,
        name: "PATH::GET_POSITION_BY_SIDE_OF_ROAD",
        rva: 0x0446_9310,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x43, 0x48],
        arg_slots: 4, // Vec3 (2) + i32 side + out Vec3*
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::IS_POINT_ON_ROAD,
        name: "PATH::IS_POINT_ON_ROAD",
        rva: 0x0445_FF20,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3C, 0x48],
        arg_slots: 2, // Vec3 (2)
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::GET_SAFE_COORD_FOR_PED,
        name: "PATH::GET_SAFE_COORD_FOR_PED",
        rva: 0x04BC_E580,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x4B, 0x48],
        arg_slots: 5, // Vec3 (2) + bool on_ground + out Vec3* + i32 flags
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::WOULD_ENTITY_BE_OCCLUDED,
        name: "ENTITY::WOULD_ENTITY_BE_OCCLUDED",
        rva: 0x03C1_8650,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x40, 0x48],
        arg_slots: 3, // u64 model + Vec3 (2)
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::CREATE_PED_OUTFIT_VARIANT,
        name: "PED::CREATE_PED_OUTFIT_VARIANT",
        rva: 0x04BC_8CF0,
        expected_prologue: &[0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, 0x83, 0x79, 0x10, 0x00, 0x48],
        arg_slots: 14, // see `peds::create_ped_args`; returns a script task
        return_kind: ReturnKind::U64,
    },
    NativeSpec {
        hash: hashes::IS_PED_IN_VEHICLE,
        name: "PED::IS_PED_IN_VEHICLE",
        rva: 0x04BF_5FA0,
        expected_prologue: &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x48, 0x83, 0x79, 0x10, 0x00],
        arg_slots: 7, // ped (2) + vehicle (2) + 3 bools
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS,
        name: "PED::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS",
        rva: 0x04BD_5CB0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x39, 0x48],
        arg_slots: 3, // ped (2) + bool
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::TASK_ENTER_VEHICLE,
        name: "TASK::TASK_ENTER_VEHICLE",
        rva: 0x04BF_A020,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x58, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x5C, 0x48],
        arg_slots: 8, // ped (2) + vehicle (2) + i32 timeout ms (-1 = none, never 0) + i32 seat + f32 speed + i32 flags
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::TASK_LEAVE_VEHICLE,
        name: "TASK::TASK_LEAVE_VEHICLE",
        rva: 0x044C_74A0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x68, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x65, 0x48],
        arg_slots: 9, // ped (2) + vehicle (2) + i32 flags + handle (2) + u64 + i32 delay
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::TASK_STAND_STILL,
        name: "TASK::TASK_STAND_STILL",
        rva: 0x044C_84E0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35, 0x48],
        arg_slots: 3, // ped (2) + i32 ms (-1 = forever)
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::TASK_WANDER_STANDARD,
        name: "TASK::TASK_WANDER_STANDARD",
        rva: 0x044C_A780,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3B, 0x48],
        arg_slots: 4, // ped (2) + f32 + i32
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::TASK_WARP_PED_INTO_VEHICLE,
        name: "TASK::TASK_WARP_PED_INTO_VEHICLE",
        rva: 0x04BF_A240,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x48, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x44, 0x48],
        arg_slots: 5, // ped (2) + vehicle (2) + i32 seat
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::IS_VEHICLE_SEAT_FREE,
        name: "VEHICLE::IS_VEHICLE_SEAT_FREE",
        rva: 0x04A8_A720,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3F, 0x48],
        arg_slots: 3, // vehicle (2) + i32 seat
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: hashes::SET_VEHICLE_MOD_ADD,
        name: "VEHICLE::SET_VEHICLE_MOD_ADD",
        rva: 0x04A7_E390,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35, 0x48],
        arg_slots: 4, // vehicle (2) + part hash + bool
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::APPLY_VEHICLE_PRESET_BY_HASH,
        name: "VEHICLE::APPLY_VEHICLE_PRESET_BY_HASH",
        rva: 0x04A7_E950,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35, 0x48],
        arg_slots: 3, // vehicle (2) + preset hash
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_VISIBLE,
        name: "ENTITY::SET_ENTITY_VISIBLE",
        rva: 0x03C1_4F80,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x39, 0x48],
        arg_slots: 3, // entity (2) + bool
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: hashes::SET_ENTITY_ALPHA,
        name: "ENTITY::SET_ENTITY_ALPHA",
        rva: 0x03C1_2E30,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3D, 0x48],
        arg_slots: 4, // entity (2) + i32 alpha + bool
        return_kind: ReturnKind::Void,
    },
];

/// Packs a slice of [`NativeValue`] arguments into a 32-byte aligned buffer, validating
/// the exact expected slot count.
pub fn pack_args(args: &[NativeValue], expected_slots: usize) -> Result<(AlignedArgs, usize), NativeError> {
    let mut buf = AlignedArgs([0u64; MAX_NATIVE_ARGS]);
    let mut cursor = 0usize;
    for arg in args {
        cursor = arg.pack_into(&mut buf.0, cursor)?;
    }
    if cursor != expected_slots {
        return Err(NativeError::WrongArgCount {
            expected: expected_slots,
            actual: cursor,
        });
    }
    Ok((buf, cursor))
}

#[derive(Clone, Copy)]
struct ResolvedEntry {
    spec: NativeSpec,
    handler: NativeHandlerFn,
}

/// Verified hash-to-handler registry that refuses unknown hashes, wrong argument counts,
/// mismatched handler prologues, and calls outside a validated script context.
pub struct NativeRegistry {
    entries: HashMap<u64, ResolvedEntry>,
}

impl NativeRegistry {
    /// Creates an empty registry (for custom registration or unit tests).
    pub fn empty() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// Resolves and prologue-verifies every [`NativeSpec`] in `specs` against a validated
    /// [`GameImage`]. Any signature mismatch rejects the entire bind.
    pub fn bind_from_image(image: &GameImage, specs: &[NativeSpec]) -> Result<Self, NativeError> {
        let mut reg = Self::empty();
        for &spec in specs {
            let ptr = image
                .check(spec.rva, spec.expected_prologue)
                .map_err(|_| NativeError::SignatureMismatch {
                    hash: spec.hash,
                    rva: spec.rva,
                })?;
            // SAFETY: `ptr` points inside the validated executable `.text` section of the
            // pinned GTA VI 1.0.2.1 image and matched its audited prologue bytes.
            let handler: NativeHandlerFn = unsafe { std::mem::transmute(ptr.as_ptr()) };
            reg.entries.insert(spec.hash, ResolvedEntry { spec, handler });
        }
        Ok(reg)
    }

    /// Registers a mock or verified native handler explicitly (used in offline host tests).
    pub fn register_handler(&mut self, spec: NativeSpec, handler: NativeHandlerFn) {
        self.entries.insert(spec.hash, ResolvedEntry { spec, handler });
    }

    /// Looks up the verified [`NativeSpec`] for `hash`.
    pub fn spec(&self, hash: u64) -> Option<&NativeSpec> {
        self.entries.get(&hash).map(|e| &e.spec)
    }

    /// Invokes a verified native handler, requiring `in_script_context == true`.
    pub fn invoke(
        &self,
        in_script_context: bool,
        hash: u64,
        args: &[NativeValue],
    ) -> Result<NativeValue, NativeError> {
        if !in_script_context {
            return Err(NativeError::NotInScriptContext);
        }
        let entry = self
            .entries
            .get(&hash)
            .ok_or(NativeError::UnknownHash(hash))?;

        let (mut aligned_args, count) = pack_args(args, entry.spec.arg_slots)?;
        let mut aligned_result = AlignedResult([0u64; RESULT_SCRATCH_QWORDS]);

        let mut call_ctx = Gta6NativeCallCtx {
            args: aligned_args.0.as_mut_ptr(),
            result: aligned_result.0.as_mut_ptr(),
            arg_count: count as i32,
            reserved: 0,
        };

        // SAFETY: `in_script_context` was checked above; `args` and `result` are 32-byte
        // aligned scratch buffers of 32 and 16 qwords respectively; handler was verified.
        unsafe {
            (entry.handler)(&mut call_ctx);
        }

        Ok(entry.spec.return_kind.decode(&aligned_result.0))
    }
}
