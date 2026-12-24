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

use crate::hideouts::blocks_vehicle_placement;
use crate::native::{hashes, NativeRegistry, NativeValue};
use crate::tick::GameContext;
use crate::vehicles::NearbyVehicles;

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
    for radius in [28.0_f32, 56.0_f32, 84.0_f32] {
        let mut best: Option<(([f32; 3], f32), f32)> = None;
        for (dx, dy) in COMPASS {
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

/// How far outside the edge of the carriageway a parked vehicle's centre goes: about half a car's
/// width, so its near wheels sit on the edge.
const VERGE_M: f32 = 1.2;

/// Delivered vehicles appear at least this far away, so they do not pop into view.
const DELIVERY_MIN_M: f32 = 70.0;
/// Further out the ground may not have streamed in yet.
const DELIVERY_MAX_M: f32 = 140.0;
const DELIVERY_IDEAL_M: f32 = 100.0;

/// Free space a vehicle needs around it.
const CLEARANCE_M: f32 = 5.0;

const COMPASS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (0.707_106_77, 0.707_106_77),
    (0.0, 1.0),
    (-0.707_106_77, 0.707_106_77),
    (-1.0, 0.0),
    (-0.707_106_77, -0.707_106_77),
    (0.0, -1.0),
    (0.707_106_77, -0.707_106_77),
];

/// A place to park next to a road, facing along with the traffic on that side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadsideSpot {
    pub pos: [f32; 3],
    pub heading_deg: f32,
    /// Distance from the middle of the road to its edge: small on quiet side streets.
    pub half_width_m: f32,
}

/// The parking spot beside a road, given its middle and the nearest point on one edge. Traffic
/// drives on the right, so the road is to the left of a parked vehicle.
pub fn beside_road(centre: [f32; 3], edge: [f32; 3]) -> Option<RoadsideSpot> {
    let (dx, dy) = (edge[0] - centre[0], edge[1] - centre[1]);
    let half_width_m = dx.hypot(dy);
    if !half_width_m.is_finite() || !(1.0..=40.0).contains(&half_width_m) || !edge[2].is_finite() {
        return None;
    }
    let (out_x, out_y) = (dx / half_width_m, dy / half_width_m);
    Some(RoadsideSpot {
        pos: [edge[0] + out_x * VERGE_M, edge[1] + out_y * VERGE_M, edge[2]],
        // Heading 0 faces +Y and grows anticlockwise, so facing (-out_y, out_x) is atan2(out_y, out_x).
        heading_deg: out_y.atan2(out_x).to_degrees(),
        half_width_m,
    })
}

/// How unsuitable `spot` is for a delivery to a player at `player` facing `facing_rad` (lower is
/// better), or `None` if it is too close or too far. Prefers quiet roads behind the player.
pub fn delivery_cost(spot: &RoadsideSpot, player: [f32; 3], facing_rad: f32) -> Option<f32> {
    let (dx, dy) = (spot.pos[0] - player[0], spot.pos[1] - player[1]);
    let dist = dx.hypot(dy);
    if !(DELIVERY_MIN_M..=DELIVERY_MAX_M).contains(&dist) {
        return None;
    }
    // 1 straight ahead, -1 straight behind.
    let ahead = (dx * -facing_rad.sin() + dy * facing_rad.cos()) / dist;
    Some(
        spot.half_width_m * 3.0
            + (dist - DELIVERY_IDEAL_M).abs() * 0.3
            + (ahead + 1.0) * 25.0
            + (spot.pos[2] - player[2]).abs(),
    )
}

/// Both sides of each road found around `around`, probing at `rings` metres from it.
fn roadside_spots(
    ctx: GameContext,
    registry: &NativeRegistry,
    around: [f32; 3],
    rings: &[f32],
) -> Vec<RoadsideSpot> {
    let probes = rings.iter().flat_map(|&r| {
        COMPASS.iter().map(move |&(x, y)| [around[0] + x * r, around[1] + y * r, around[2]])
    });
    let mut nodes: Vec<[f32; 3]> = Vec::new();
    for probe in std::iter::once(around).chain(probes) {
        if let Some((node, _)) = query_road_node_25m(ctx, registry, probe) {
            if nodes.iter().all(|n| (n[0] - node[0]).hypot(n[1] - node[1]) > 3.0) {
                nodes.push(node);
            }
        }
    }
    nodes
        .into_iter()
        .flat_map(|node| [(node, 0), (node, 1)])
        .filter_map(|(node, side)| {
            let mut edge = AlignedVec4::default();
            let found = ctx.call(
                registry,
                hashes::GET_POSITION_BY_SIDE_OF_ROAD,
                &[
                    NativeValue::Vec3(node),
                    NativeValue::Int(side),
                    NativeValue::U64(&raw mut edge as u64),
                ],
            );
            // SAFETY: the native writes `edge` through the pointer above.
            let edge = unsafe { std::ptr::read_volatile(&raw const edge) }.0;
            (found == Ok(NativeValue::Bool(true))).then_some(())?;
            beside_road(node, [edge[0], edge[1], edge[2]])
        })
        .collect()
}

/// Whether no vehicle is in the way at `spot`. Where the list does not reach nothing is known, which
/// is not good enough.
fn is_clear(vehicles: &NearbyVehicles, spot: &RoadsideSpot, half_length: f32) -> bool {
    /// Longer than this, as with a trailer, the traffic in the next lane would always be too near.
    const LONG_M: f32 = 6.0;
    if half_length > LONG_M {
        return vehicles.is_in_way(spot.pos, spot.heading_deg.to_radians(), half_length) == Some(false);
    }
    vehicles.is_near(spot.pos, CLEARANCE_M.max(half_length + 2.0)) == Some(false)
}

fn is_off_road(ctx: GameContext, registry: &NativeRegistry, spot: &RoadsideSpot) -> bool {
    ctx.call(registry, hashes::IS_POINT_ON_ROAD, &[NativeValue::Vec3(spot.pos)])
        == Ok(NativeValue::Bool(false))
}

/// A point a pedestrian can stand on near `pos`, if there is one within a few metres. Also tells
/// open ground from the inside of a wall.
pub fn standing_point(ctx: GameContext, registry: &NativeRegistry, pos: [f32; 3]) -> Option<[f32; 3]> {
    safe_point(ctx, registry, pos, false)
}

/// Whether a pavement runs beside `pos`, as it does along a road and not down the middle of one.
pub fn is_beside_pavement(ctx: GameContext, registry: &NativeRegistry, pos: [f32; 3]) -> bool {
    const BESIDE_M: f32 = 4.0;
    safe_point(ctx, registry, pos, true).is_some_and(|at| (at[0] - pos[0]).hypot(at[1] - pos[1]) <= BESIDE_M)
}

fn safe_point(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    on_pavement: bool,
) -> Option<[f32; 3]> {
    let mut out = AlignedVec4::default();
    let found = ctx.call(
        registry,
        hashes::GET_SAFE_COORD_FOR_PED,
        &[
            NativeValue::Vec3(pos),
            NativeValue::Bool(on_pavement),
            NativeValue::U64(&raw mut out as u64),
            NativeValue::Int(0),
        ],
    );
    // SAFETY: the native writes `out` through the pointer above.
    let [x, y, z, _] = unsafe { std::ptr::read_volatile(&raw const out) }.0;
    let near = (x - pos[0]).hypot(y - pos[1]) <= 6.0 && (z - pos[2]).abs() <= 4.0;
    (found == Ok(NativeValue::Bool(true)) && near).then_some([x, y, z])
}

/// Where someone would wait for a taxi near `around`, and which way they face to see it come: on
/// the pavement of the nearest road, on the same level, never on the road itself.
pub fn waiting_spot(ctx: GameContext, registry: &NativeRegistry, around: [f32; 3]) -> Option<([f32; 3], f32)> {
    const WITHIN_M: f32 = 45.0;
    const LEVEL_M: f32 = 2.5;
    let dist = |at: [f32; 3]| (at[0] - around[0]).hypot(at[1] - around[1]);
    let mut spots = roadside_spots(ctx, registry, around, &[20.0, 40.0]);
    spots.retain(|spot| dist(spot.pos) <= WITHIN_M && (spot.pos[2] - around[2]).abs() <= LEVEL_M);
    spots.sort_by(|a, b| dist(a.pos).total_cmp(&dist(b.pos)));
    spots.into_iter().find_map(|spot| {
        let at = standing_point(ctx, registry, spot.pos)?;
        let beside = (at[0] - spot.pos[0]).hypot(at[1] - spot.pos[1]) <= 4.0 && (at[2] - spot.pos[2]).abs() <= 1.5;
        let on_road = ctx.call(registry, hashes::IS_POINT_ON_ROAD, &[NativeValue::Vec3(at)]);
        // A parked car here would have the road on its left.
        let to_road = spot.heading_deg.to_radians() + std::f32::consts::FRAC_PI_2;
        (beside && on_road == Ok(NativeValue::Bool(false))).then_some((at, to_road))
    })
}

/// Whether `model_hash` standing at `pos` would be hidden from the camera.
pub(crate) fn is_hidden(ctx: GameContext, registry: &NativeRegistry, pos: [f32; 3], model_hash: u64) -> bool {
    ctx.call(
        registry,
        hashes::WOULD_ENTITY_BE_OCCLUDED,
        &[NativeValue::U64(model_hash), NativeValue::Vec3(pos)],
    ) == Ok(NativeValue::Bool(true))
}

/// The first of `spots` clear of vehicles and off the road, with room for `half_length` to either end.
fn first_usable(
    ctx: GameContext,
    registry: &NativeRegistry,
    spots: &[RoadsideSpot],
    half_length: f32,
    vehicles: &NearbyVehicles,
) -> Option<RoadsideSpot> {
    /// Each costs several searches for somewhere to stand.
    const MOST_TO_TRY: usize = 12;
    let end = half_length - 0.8;
    let has_room = |spot: &RoadsideSpot| {
        let (sin, cos) = spot.heading_deg.to_radians().sin_cos();
        [0.0, -end, end, -end / 2.0, end / 2.0].iter().all(|along| {
            let point = [spot.pos[0] - sin * along, spot.pos[1] + cos * along, spot.pos[2]];
            standing_point(ctx, registry, point).is_some_and(|safe| crate::parking::is_room_at(point, safe))
        })
    };
    spots
        .iter()
        .copied()
        .filter(|spot| is_clear(vehicles, spot, half_length) && is_off_road(ctx, registry, spot))
        .take(MOST_TO_TRY)
        .find(has_room)
}

/// The side of the road closest to `around`, for a marker: somewhere to drive to, never indoors.
/// `None` while no road is loaded there.
pub fn roadside_by(ctx: GameContext, registry: &NativeRegistry, around: [f32; 3]) -> Option<[f32; 3]> {
    closest_on_level(roadside_spots(ctx, registry, around, &[20.0, 45.0]).iter().map(|spot| spot.pos), around)
}

/// Near enough to the venue that its vehicle is looked for from there.
const MARKER_WITHIN_M: f32 = 65.0;

fn closest_on_level(spots: impl Iterator<Item = [f32; 3]>, around: [f32; 3]) -> Option<[f32; 3]> {
    let away = |at: &[f32; 3]| (at[0] - around[0]).hypot(at[1] - around[1]);
    spots
        .filter(|at| away(at) <= MARKER_WITHIN_M && (at[2] - around[2]).abs() <= 8.0)
        .min_by(|a, b| away(a).total_cmp(&away(b)))
}

/// A free parking spot at the side of a road near `around`, such as a taxi stand, where
/// `is_allowed` says so.
pub fn find_parking_spot(
    ctx: GameContext,
    registry: &NativeRegistry,
    around: [f32; 3],
    half_length: f32,
    vehicles: &NearbyVehicles,
    is_allowed: impl Fn([f32; 3]) -> bool,
) -> Option<RoadsideSpot> {
    let rings: &[f32] = if blocks_vehicle_placement(ctx, around) {
        &[25.0, 50.0, 80.0, 110.0, 135.0]
    } else {
        &[25.0, 50.0, 80.0]
    };
    let mut spots = roadside_spots(ctx, registry, around, rings);
    spots.retain(|spot| !blocks_vehicle_placement(ctx, spot.pos) && is_allowed(spot.pos));
    let dist = |s: &RoadsideSpot| (s.pos[0] - around[0]).hypot(s.pos[1] - around[1]);
    spots.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
    first_usable(ctx, registry, &spots, half_length, vehicles)
}

/// Where to deliver `model_hash`: at the side of a quiet road about a block away, out of the
/// player's sight if possible, else at any free roadside near the player. `facing_rad` is the
/// player's `GET_ENTITY_HEADING`, in radians. Returns the position and the heading in degrees, or
/// `None` rather than leave a vehicle in the middle of a road.
pub fn find_delivery_spot(
    ctx: GameContext,
    registry: &NativeRegistry,
    player_pos: [f32; 3],
    facing_rad: f32,
    model_hash: u64,
    vehicles: &NearbyVehicles,
) -> Option<([f32; 3], f32)> {
    const HALF_LENGTH_M: f32 = 3.0;
    let mut ranked: Vec<_> = roadside_spots(ctx, registry, player_pos, &[75.0, 100.0, 125.0])
        .into_iter()
        .filter(|s| !blocks_vehicle_placement(ctx, s.pos))
        .filter_map(|s| delivery_cost(&s, player_pos, facing_rad).map(|cost| (cost, s)))
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (hidden, seen): (Vec<_>, Vec<_>) =
        ranked.iter().map(|r| r.1).partition(|s| is_hidden(ctx, registry, s.pos, model_hash));
    first_usable(ctx, registry, &hidden, HALF_LENGTH_M, vehicles)
        .or_else(|| first_usable(ctx, registry, &seen, HALF_LENGTH_M, vehicles))
        .or_else(|| {
            // Any free roadside nearby, but not where the player is standing.
            let dist = |s: &RoadsideSpot| (s.pos[0] - player_pos[0]).hypot(s.pos[1] - player_pos[1]);
            let mut near = roadside_spots(ctx, registry, player_pos, &[25.0, 50.0, 80.0]);
            near.retain(|s| dist(s) >= 15.0 && !blocks_vehicle_placement(ctx, s.pos));
            near.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
            first_usable(ctx, registry, &near, HALF_LENGTH_M, vehicles)
        })
        .map(|spot| (spot.pos, spot.heading_deg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    /// The way a vehicle with this heading faces.
    fn facing(heading_deg: f32) -> [f32; 2] {
        let h = heading_deg.to_radians();
        [-h.sin(), h.cos()]
    }

    #[test]
    fn a_marker_goes_to_the_closest_road_on_the_same_level() {
        let spots = [[30.0, 0.0, 5.0], [12.0, 0.0, 25.0], [0.0, 18.0, 6.0]];
        assert_eq!(closest_on_level(spots.into_iter(), [0.0, 0.0, 5.0]), Some([0.0, 18.0, 6.0]));
        assert_eq!(closest_on_level([[80.0, 0.0, 5.0]].into_iter(), [0.0, 0.0, 5.0]), None);
    }

    #[test]
    fn a_parked_vehicle_is_off_the_road_with_the_traffic_on_its_left() {
        // A north-south road 7 m wide: the eastern kerb carries northbound traffic.
        let east = beside_road([100.0, 50.0, 7.0], [103.5, 50.0, 7.0]).unwrap();
        assert!(east.pos[0] > 104.0 && east.pos[0] < 105.5, "{east:?}");
        assert_eq!(east.half_width_m, 3.5);
        assert!(facing(east.heading_deg)[1] > 0.99, "faces north: {east:?}");

        let west = beside_road([100.0, 50.0, 7.0], [96.5, 50.0, 7.0]).unwrap();
        assert!(west.pos[0] < 96.0);
        assert!(facing(west.heading_deg)[1] < -0.99, "faces south: {west:?}");
    }

    #[test]
    fn an_edge_that_is_not_beside_the_road_is_rejected() {
        assert_eq!(beside_road([0.0; 3], [0.2, 0.0, 0.0]), None);
        assert_eq!(beside_road([500.0, 0.0, 0.0], [0.0; 3]), None);
        assert_eq!(beside_road([0.0; 3], [f32::NAN, 0.0, 0.0]), None);
    }

    #[test]
    fn deliveries_go_a_block_away_to_quiet_roads_behind_the_player() {
        let spot = |x: f32, y: f32, half_width_m: f32| RoadsideSpot { pos: [x, y, 0.0], heading_deg: 0.0, half_width_m };
        let north = 0.0; // radians
        let cost = |s: RoadsideSpot| delivery_cost(&s, [0.0; 3], north);

        assert_eq!(cost(spot(0.0, -40.0, 4.0)), None, "too close");
        assert_eq!(cost(spot(0.0, -200.0, 4.0)), None, "too far");
        assert!(cost(spot(0.0, -100.0, 4.0)) < cost(spot(0.0, 100.0, 4.0)), "behind beats ahead");
        assert!(cost(spot(0.0, -100.0, 4.0)) < cost(spot(0.0, -100.0, 14.0)), "quiet beats busy");
        // Facing west is a heading of a quarter turn, in radians.
        let west = std::f32::consts::FRAC_PI_2;
        let behind = delivery_cost(&spot(100.0, 0.0, 4.0), [0.0; 3], west);
        assert!(behind < delivery_cost(&spot(-100.0, 0.0, 4.0), [0.0; 3], west));
    }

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
