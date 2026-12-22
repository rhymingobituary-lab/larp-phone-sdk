//! Binary-verified GTA VI `1.0.2.1` mission GPS route, waypoint, and map blip helpers.
//!
//! - **Mission GPS routes** use `PATH::_INIT_SCRIPTED_GPS_ROUTE_PARAMS` (`0x899A7A8AEDA43CE7`),
//!   `PATH::_START_SCRIPTED_GPS_ROUTE` (`0x4099BB3CF947ADCE`), and
//!   `PATH::_STOP_ROUTE_IN_GPS_SLOT` (`0xFD65655FBAC675BE`) in slots `1..=255`, keeping
//!   completely separate from the player's normal map waypoint in slot `0`.
//! - **Clean map icons** (homes, dealerships) use `BLIP_STYLE_SAFEHOUSE` (`0xFA79D23F`) with
//!   stock `JOAAT32` sprites so they appear cleanly on the pause map without leaving permanent
//!   destination/route markers on the in-game HUD.
//! - **Player waypoints** use `HUD::_SET_NEW_WAYPOINT_AT_COORD` (`0x43D5F41AED047FF0`) with its
//!   audited 4-cell unpacked `(f32, f32, f32, i32)` ABI.

use crate::native::{hashes, NativeRegistry, NativeValue};
use crate::tick::GameContext;

/// Stock pause-map / nearby-radar icon style (no permanent HUD route marker).
pub const BLIP_STYLE_SAFEHOUSE: u32 = 0xFA79_D23F;
/// Active destination / waypoint marker style (use only for temporary active mission legs).
pub const BLIP_STYLE_WAYPOINT: u32 = 0x85C4_987B;

/// Stock GTA VI `1.0.2.1` JOAAT32 blip sprites (verified from live runtime dump).
pub const BLIP_SPRITE_HOUSE: u32 = 0x9386_A142;
pub const BLIP_SPRITE_GARAGE: u32 = 0x79B2_3F08;
pub const BLIP_SPRITE_CAR: u32 = 0x6825_49AA;

/// Stock GTA VI `1.0.2.1` JOAAT32 HUD colour hashes (verified in `game_scarlett_master.exe`).
/// `COLOR_OBJECTIVE` is GTA VI's native story-mission magenta/pink route & objective colour.
pub const COLOR_OBJECTIVE: u32 = 0x0490_DEB3;
pub const COLOR_YELLOW: u32 = 0x9608_5F9C;
pub const COLOR_WHITE: u32 = 0x41DD_2EAF;
pub const COLOR_RED: u32 = 0x333F_C632;

/// Dedicated scripted GPS slot for `WageSlave` mission routes (slot 0 is the player's waypoint).
pub const WAGESLAVE_GPS_SLOT: i32 = 2;

// Audited offsets inside the 0x40-byte scripted GPS params struct (1.0.2.1).
const PARAMS_SLOT: usize = 0x08;
const PARAMS_COLOUR: usize = 0x1C;
const PARAMS_FLAGS: usize = 0x20;
const PARAMS_SETTINGS: usize = 0x28;
const PARAMS_TARGET: usize = 0x30;

// Target type hash checked by `PATH::_START_SCRIPTED_GPS_ROUTE` (`0x143C22860`) for point/entity.
const TARGET_POINT_OR_ENTITY_TYPE: u64 = 0x97EA_D593_B2EF_6F44;

#[repr(C)]
struct TypeDescriptor {
    unread: [u64; 2],
    type_hash: u64,
}

static POINT_OR_ENTITY_DESC: TypeDescriptor = TypeDescriptor {
    unread: [0, 0],
    type_hash: TARGET_POINT_OR_ENTITY_TYPE,
};

/// 16-byte-aligned storage whose `header` sits at `+0x08` so `point_lo`/`point_hi` sits at a
/// 16-byte boundary for `vmovaps` inside `PATH::_START_SCRIPTED_GPS_ROUTE`.
#[repr(C, align(16))]
struct TargetStorage {
    pad: u64,
    header: *const TypeDescriptor,
    point_lo: u64,
    point_hi: u64,
    entity_lo: u64,
    entity_hi: u64,
}

#[repr(C, align(16))]
struct ParamsBuffer([u8; 0x40]);

impl ParamsBuffer {
    fn new() -> Self {
        Self([0u8; 0x40])
    }

    fn put_u32(&mut self, offset: usize, val: u32) {
        self.0[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
    }

    fn put_u64(&mut self, offset: usize, val: u64) {
        self.0[offset..offset + 8].copy_from_slice(&val.to_le_bytes());
    }
}

/// Starts a story-mission-style GPS route in `slot` (`1..=255`, keeping clear of player waypoint
/// slot `0`) using GTA VI's native `PATH::_INIT_SCRIPTED_GPS_ROUTE_PARAMS` and
/// `PATH::_START_SCRIPTED_GPS_ROUTE`.
pub fn start_mission_gps_route(
    ctx: GameContext,
    registry: &NativeRegistry,
    slot: i32,
    color_hash: u32,
    pos: [f32; 3],
) -> bool {
    if !(0..=255).contains(&slot) || !pos.iter().all(|v| v.is_finite()) {
        return false;
    }

    let mut params = ParamsBuffer::new();
    let target = TargetStorage {
        pad: 0,
        header: &POINT_OR_ENTITY_DESC as *const TypeDescriptor,
        point_lo: (pos[0].to_bits() as u64) | ((pos[1].to_bits() as u64) << 32),
        point_hi: pos[2].to_bits() as u64,
        entity_lo: 0,
        entity_hi: 0,
    };

    // Both PATH natives read `rdi = *rcx`, where `rcx = args[0]`, so pass the address of a stack
    // cell holding the pointer to `params` (verified in `0x143C2D29F` and `0x143C2287C`).
    let cell: u64 = params.0.as_mut_ptr() as usize as u64;
    let cell_ptr: u64 = (&cell as *const u64) as usize as u64;

    if ctx
        .call(
            registry,
            hashes::INIT_SCRIPTED_GPS_ROUTE_PARAMS,
            &[NativeValue::U64(cell_ptr)],
        )
        .is_err()
    {
        return false;
    }

    params.put_u32(PARAMS_SLOT, slot as u32);
    if color_hash != 0 {
        params.put_u32(PARAMS_COLOUR, color_hash);
    }
    params.put_u32(PARAMS_FLAGS, 0);
    params.put_u64(PARAMS_SETTINGS, 0);
    params.put_u64(
        PARAMS_TARGET,
        (&target.header as *const *const TypeDescriptor) as usize as u64,
    );

    ctx.call(
        registry,
        hashes::START_SCRIPTED_GPS_ROUTE,
        &[NativeValue::U64(cell_ptr)],
    )
    .is_ok()
}

/// Stops any active scripted GPS route in `slot` (`0..=255`).
pub fn stop_gps_route(ctx: GameContext, registry: &NativeRegistry, slot: i32) -> bool {
    if !(0..=255).contains(&slot) {
        return false;
    }
    ctx.call(
        registry,
        hashes::STOP_ROUTE_IN_GPS_SLOT,
        &[NativeValue::Int(slot)],
    )
    .is_ok()
}

/// Sets the player's standard removable map waypoint using GTA VI's unpacked 4-cell ABI.
pub fn set_player_waypoint(ctx: GameContext, registry: &NativeRegistry, pos: [f32; 3]) -> bool {
    if !pos.iter().all(|v| v.is_finite()) {
        return false;
    }
    ctx.call(
        registry,
        hashes::SET_NEW_WAYPOINT_AT_COORD,
        &[
            NativeValue::Float(pos[0]),
            NativeValue::Float(pos[1]),
            NativeValue::Float(pos[2]),
            NativeValue::Int(0),
        ],
    )
    .is_ok()
}

/// Places a clean pause-map icon (`BLIP_STYLE_SAFEHOUSE`, no permanent HUD route marker),
/// optionally overriding its stock `JOAAT32` sprite and HUD colour.
pub fn add_map_icon_blip(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    sprite: Option<u32>,
    color: Option<u32>,
) -> Option<i32> {
    if !ctx.has_script_handler() || !pos.iter().all(|v| v.is_finite()) {
        return None;
    }
    let blip_id = match ctx.call(
        registry,
        hashes::BLIP_ADD_FOR_COORDS,
        &[
            NativeValue::Uint(BLIP_STYLE_SAFEHOUSE),
            NativeValue::Vec3(pos),
        ],
    ) {
        Ok(NativeValue::Int(id)) if id != 0 => id,
        _ => return None,
    };

    if let Some(spr) = sprite {
        let _ = ctx.call(
            registry,
            hashes::SET_BLIP_SPRITE,
            &[
                NativeValue::Int(blip_id),
                NativeValue::Uint(spr),
                NativeValue::Bool(true),
            ],
        );
    }
    if let Some(col) = color {
        let _ = ctx.call(
            registry,
            hashes::BLIP_OVERRIDE_COLOUR,
            &[
                NativeValue::Int(blip_id),
                NativeValue::Bool(true),
                NativeValue::Uint(col),
            ],
        );
    }
    Some(blip_id)
}

/// Places a temporary active-mission leg destination blip tinted with `color`.
pub fn add_mission_leg_blip(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    color: u32,
) -> Option<i32> {
    add_mission_blip_with_sprite(ctx, registry, pos, None, color)
}

/// Places a temporary active-mission vehicle blip (`BLIP_SPRITE_CAR`) tinted with `color`.
pub fn add_mission_vehicle_blip(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    color: u32,
) -> Option<i32> {
    add_mission_blip_with_sprite(ctx, registry, pos, Some(BLIP_SPRITE_CAR), color)
}

fn add_mission_blip_with_sprite(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    sprite: Option<u32>,
    color: u32,
) -> Option<i32> {
    if !ctx.has_script_handler() || !pos.iter().all(|v| v.is_finite()) {
        return None;
    }
    let blip_id = match ctx.call(
        registry,
        hashes::BLIP_ADD_FOR_COORDS,
        &[
            NativeValue::Uint(BLIP_STYLE_WAYPOINT),
            NativeValue::Vec3(pos),
        ],
    ) {
        Ok(NativeValue::Int(id)) if id != 0 => id,
        _ => return None,
    };
    // Apply colour AFTER sprite because SET_BLIP_SPRITE resets the colour override.
    if let Some(spr) = sprite {
        let _ = ctx.call(
            registry,
            hashes::SET_BLIP_SPRITE,
            &[
                NativeValue::Int(blip_id),
                NativeValue::Uint(spr),
                NativeValue::Bool(true),
            ],
        );
    }
    if color != 0 {
        let _ = ctx.call(
            registry,
            hashes::BLIP_OVERRIDE_COLOUR,
            &[
                NativeValue::Int(blip_id),
                NativeValue::Bool(true),
                NativeValue::Uint(color),
            ],
        );
    }
    Some(blip_id)
}

/// Removes a blip via `MAP::REMOVE_BLIP`, passing a pointer to the `i32` handle as required by
/// the `1.0.2.1` handler (`0x1444C2080`).
pub fn remove_blip(ctx: GameContext, registry: &NativeRegistry, mut blip_id: i32) -> bool {
    if blip_id == 0 {
        return false;
    }
    let ptr = (&mut blip_id as *mut i32) as usize as u64;
    ctx.call(registry, hashes::REMOVE_BLIP, &[NativeValue::U64(ptr)])
        .is_ok()
}

/// 16-byte-aligned output vector required by `PATH::GET_CLOSEST_VEHICLE_NODE_WITH_HEADING`
/// (`vmovaps` store at `0x018102D7`).
#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct AlignedVec4([f32; 4]);

/// Single-point query against `PATH::GET_CLOSEST_VEHICLE_NODE_WITH_HEADING` (`0x0445DBE0`).
///
/// Binary note (`0x01810254` / `.rdata:0x0617D6A0`): when `nthClosest == 0`, GTA VI hardcodes a
/// **`25.0m`** search radius (`radii[1] = 25.0f`) and writes heading in **RADIANS**.
fn query_road_node_25m(
    ctx: GameContext,
    registry: &NativeRegistry,
    search_pos: [f32; 3],
) -> Option<([f32; 3], f32)> {
    if !search_pos.iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut out_pos = AlignedVec4::default();
    let mut out_heading_rad: f32 = 0.0;
    let ok = matches!(
        ctx.call(
            registry,
            hashes::GET_CLOSEST_VEHICLE_NODE_WITH_HEADING,
            &[
                NativeValue::Vec3(search_pos),
                NativeValue::U64((&mut out_pos as *mut AlignedVec4) as usize as u64),
                NativeValue::U64((&mut out_heading_rad as *mut f32) as usize as u64),
                NativeValue::Int(1), // road nodes
            ],
        ),
        Ok(NativeValue::Bool(true))
    );
    if !ok {
        return None;
    }
    let pos = [out_pos.0[0], out_pos.0[1], out_pos.0[2]];
    if !pos.iter().all(|v| v.is_finite())
        || !out_heading_rad.is_finite()
        || (pos[0].abs() < 0.01 && pos[1].abs() < 0.01)
    {
        return None;
    }
    Some((pos, out_heading_rad.to_degrees()))
}

/// Finds the closest real road node + heading (in degrees) near `search_pos` using GTA VI's
/// `PATH::GET_CLOSEST_VEHICLE_NODE_WITH_HEADING` (`0x0445DBE0`).
///
/// Because the native's internal radius is capped at `25.0m`, building-centered POIs (motels,
/// hotels, malls, depots) often miss on a single query. When the center query misses, this
/// helper sweeps concentric 8-direction rings at `28m`, `56m`, and `84m` (covering up to ~109m)
/// and picks the closest valid road node to `search_pos`.
pub fn find_closest_road_spot(
    ctx: GameContext,
    registry: &NativeRegistry,
    search_pos: [f32; 3],
) -> Option<([f32; 3], f32)> {
    if let Some(hit) = query_road_node_25m(ctx, registry, search_pos) {
        return Some(hit);
    }
    const DIRS: [(f32, f32); 8] = [
        (1.0, 0.0),
        (0.707_106_77, 0.707_106_77),
        (0.0, 1.0),
        (-0.707_106_77, 0.707_106_77),
        (-1.0, 0.0),
        (-0.707_106_77, -0.707_106_77),
        (0.0, -1.0),
        (0.707_106_77, -0.707_106_77),
    ];
    for radius in [28.0_f32, 56.0_f32, 84.0_f32] {
        let mut best: Option<(([f32; 3], f32), f32)> = None;
        for (dx, dy) in DIRS {
            let probe = [
                search_pos[0] + dx * radius,
                search_pos[1] + dy * radius,
                search_pos[2],
            ];
            if let Some((pos, hdg)) = query_road_node_25m(ctx, registry, probe) {
                let d2 = (pos[0] - search_pos[0]).powi(2) + (pos[1] - search_pos[1]).powi(2);
                if best.is_none_or(|(_, best_d2)| d2 < best_d2) {
                    best = Some(((pos, hdg), d2));
                }
            }
        }
        if let Some((hit, _)) = best {
            return Some(hit);
        }
    }
    None
}

/// Picks a discreet out-of-sight delivery spot on a real road roughly `45m` behind the player's
/// facing direction (so the car never pops in right in front of the camera). Falls back to `32m`
/// behind the player if no nearby road node resolves.
pub fn find_out_of_sight_delivery_spot(
    ctx: GameContext,
    registry: &NativeRegistry,
    player_pos: [f32; 3],
    player_heading_deg: f32,
) -> ([f32; 3], f32) {
    // GTA heading: 0 deg = +Y (north), 90 deg = -X (west); forward = (-sin(h), cos(h)).
    // Behind player = (+sin(h), -cos(h)).
    let h_rad = player_heading_deg.to_radians();
    let behind_x = h_rad.sin();
    let behind_y = -h_rad.cos();

    for dist in [45.0_f32, 65.0_f32, 30.0_f32] {
        let probe = [
            player_pos[0] + behind_x * dist,
            player_pos[1] + behind_y * dist,
            player_pos[2],
        ];
        if let Some((node_pos, node_hdg)) = find_closest_road_spot(ctx, registry, probe) {
            let dx = node_pos[0] - player_pos[0];
            let dy = node_pos[1] - player_pos[1];
            let d = (dx * dx + dy * dy).sqrt();
            if (18.0..=110.0).contains(&d) {
                return ([node_pos[0], node_pos[1], node_pos[2] + 0.5], node_hdg);
            }
        }
    }

    // Fallback: 32m behind the player if off-road / remote beach.
    (
        [
            player_pos[0] + behind_x * 32.0,
            player_pos[1] + behind_y * 32.0,
            player_pos[2] + 0.5,
        ],
        player_heading_deg,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn target_storage_satisfies_vmovaps_alignment_and_offsets() {
        assert_eq!(align_of::<TargetStorage>(), 16);
        assert_eq!(offset_of!(TargetStorage, header) % 16, 8);
        assert_eq!(
            offset_of!(TargetStorage, point_lo) - offset_of!(TargetStorage, header),
            0x08
        );
        assert_eq!(
            offset_of!(TargetStorage, entity_lo) - offset_of!(TargetStorage, header),
            0x18
        );
        assert_eq!(offset_of!(TypeDescriptor, type_hash), 0x10);
        assert_eq!(align_of::<ParamsBuffer>(), 16);
        assert_eq!(size_of::<ParamsBuffer>(), 0x40);
    }
}
