//! Finds a free parking space: one the game itself parks cars in, or a gap between two cars parked in
//! one row, as the game only lists the spaces it has a car for. Never one made up around a single car:
//! those ended up on roads, indoors and in walls.

use crate::hideouts::blocks_vehicle_placement;
use crate::image::GameImage;
use crate::native::{hashes, NativeRegistry, NativeSpec, NativeValue, ReturnKind};
use crate::spaces::{Space, SpaceList, Standing, VehicleList};
use crate::tick::GameContext;
use crate::vehicles::NearbyVehicles;

const GET_GROUND_Z_AND_NORMAL: u64 = 0x9CE6_1954_D5D6_3565;

pub struct Parking {
    natives: NativeRegistry,
    /// `None` if the game does not keep its spaces where expected.
    spaces: Option<SpaceList>,
    traffic: Option<VehicleList>,
}

pub fn bind(image: &GameImage) -> Option<Parking> {
    let natives = NativeRegistry::bind_from_image(
        image,
        &[
            NativeSpec {
                hash: GET_GROUND_Z_AND_NORMAL,
                name: "MISC::GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD",
                rva: 0x03E8_5910,
                expected_prologue: &[
                    0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78,
                    0x2D,
                ],
                arg_slots: 4,
                return_kind: ReturnKind::Bool,
            },
        ],
    )
    .ok()?;
    Some(Parking { natives, spaces: SpaceList::bind(image), traffic: VehicleList::bind(image) })
}

#[derive(Clone, Copy)]
struct ParkingBay {
    pos: [f32; 3],
    heading_rad: f32,
    half_length: f32,
}

impl ParkingBay {
    fn spawn_position(self) -> ([f32; 3], f32) {
        (
            [self.pos[0], self.pos[1], self.pos[2] + 0.5],
            self.heading_rad.to_degrees(),
        )
    }

    fn along(self, distance: f32) -> [f32; 3] {
        [
            self.pos[0] - self.heading_rad.sin() * distance,
            self.pos[1] + self.heading_rad.cos() * distance,
            self.pos[2],
        ]
    }

    fn points(self) -> [[f32; 3]; 3] {
        let end = self.half_length - 1.0;
        [-end, 0.0, end].map(|offset| self.along(offset))
    }

    /// Whether a vehicle stands in it, or `None` if that cannot be told from here.
    fn is_taken(self, vehicles: &NearbyVehicles) -> Option<bool> {
        vehicles.is_in_way(self.pos, self.heading_rad, self.half_length)
    }
}

#[derive(Clone, Copy)]
pub struct VehiclePlacement {
    pub pos: [f32; 3],
    pub heading_deg: f32,
    /// The ground it takes up, to see whether that is still free.
    footprint: Option<ParkingBay>,
    is_parking_bay: bool,
}

impl VehiclePlacement {
    pub fn fixed(pos: [f32; 3], heading_deg: f32) -> Self {
        Self {
            pos,
            heading_deg,
            footprint: None,
            is_parking_bay: false,
        }
    }

    fn in_bay(bay: ParkingBay) -> Self {
        let (pos, heading_deg) = bay.spawn_position();
        Self {
            pos,
            heading_deg,
            footprint: Some(bay),
            is_parking_bay: true,
        }
    }

    fn at_roadside(pos: [f32; 3], heading_deg: f32, half_length: f32) -> Self {
        let footprint = ParkingBay { pos, heading_rad: heading_deg.to_radians(), half_length };
        Self { is_parking_bay: false, ..Self::in_bay(footprint) }
    }

    /// The same ground, with the vehicle itself `by` metres further forward on it.
    #[must_use]
    pub fn moved_forward(self, by: f32) -> Self {
        let (sin, cos) = self.heading_deg.to_radians().sin_cos();
        Self { pos: [self.pos[0] - sin * by, self.pos[1] + cos * by, self.pos[2]], ..self }
    }

    pub fn is_parking_bay(self) -> bool {
        self.is_parking_bay
    }

    /// Whether this spot has become blocked while waiting to park or submit a spawn.
    pub fn became_unavailable(self, ctx: GameContext, registry: &NativeRegistry, parking: Option<&Parking>) -> bool {
        blocks_vehicle_placement(ctx, self.pos)
            || self.footprint.is_some_and(|ground| ground.is_taken(&all_vehicles(ctx, registry, parking).0) == Some(true))
    }
}

/// Every vehicle there is, and which way each faces; or else those near the player, and `None`.
fn all_vehicles(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: Option<&Parking>,
) -> (NearbyVehicles, Option<Vec<Standing>>) {
    let nearby = NearbyVehicles::find(ctx, registry);
    let known: Vec<_> = nearby.all().iter().map(|(_, at)| *at).collect();
    match parking.and_then(|parking| parking.traffic?.all(&known)) {
        Some(all) => (NearbyVehicles::everywhere(all.iter().map(|car| car.pos).collect()), Some(all)),
        None => (nearby, None),
    }
}

/// `dist` metres in front of a player at `player`, whose `GET_ENTITY_HEADING` (radians) is
/// `heading_rad`. For aircraft and boats, which have no parking spaces.
pub fn ahead_of(player: [f32; 3], heading_rad: f32, dist: f32) -> VehiclePlacement {
    VehiclePlacement::fixed(
        [
            player[0] - dist * heading_rad.sin(),
            player[1] + dist * heading_rad.cos(),
            player[2] + 0.5,
        ],
        heading_rad.to_degrees(),
    )
}

/// What is no road vehicle, and so has no use for a parking space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Craft {
    Boat,
    Helicopter,
    Plane,
}

impl Craft {
    /// Half its length and half its width or span, for the largest of its kind on sale.
    const fn half_size(self) -> (f32, f32) {
        match self {
            Self::Boat => (6.0, 2.0),
            Self::Helicopter => (8.0, 6.0),
            Self::Plane => (12.0, 11.0),
        }
    }
}

/// Where someone's feet are below what the game gives as their position.
const FEET_M: f32 = 1.0;

/// The height of the water at `at`, if there is any there.
fn water_at(ctx: GameContext, registry: &NativeRegistry, at: [f32; 3]) -> Option<f32> {
    let mut height = f32::NAN;
    let args = [NativeValue::Vec3(at), NativeValue::U64(&raw mut height as u64)];
    let found = ctx.call(registry, hashes::GET_WATER_HEIGHT_NO_WAVES, &args);
    // SAFETY: the native wrote `height` through the pointer above.
    let height = unsafe { std::ptr::read_volatile(&raw const height) };
    (found == Ok(NativeValue::Bool(true)) && height.is_finite()).then_some(height)
}

/// Whether a boat floats where the water stands at `water` over ground at `ground`, for a player at
/// `player_z` to reach it.
fn can_float(player_z: f32, water: f32, ground: Option<f32>) -> bool {
    const DEEP_ENOUGH_M: f32 = 1.0;
    const DOWN_TO_IT_M: f32 = 12.0;
    (-2.0..=DOWN_TO_IT_M).contains(&(player_z - water)) && ground.is_none_or(|z| water - z >= DEEP_ENOUGH_M)
}

/// Points all over a rectangle around `centre`, no more than 3 m apart.
fn all_over(centre: [f32; 3], heading_rad: f32, (half_length, half_width): (f32, f32)) -> Vec<[f32; 3]> {
    let steps = |half: f32| {
        let count = (half / 3.0).ceil() as i16;
        (-count..=count).map(move |i| half * f32::from(i) / f32::from(count))
    };
    let (sin, cos) = heading_rad.sin_cos();
    steps(half_length)
        .flat_map(|along| steps(half_width).map(move |aside| (along, aside)))
        .map(|(along, aside)| {
            [centre[0] - sin * along + cos * aside, centre[1] + cos * along + sin * aside, centre[2]]
        })
        .collect()
}

/// Half the length and half the width of a craft with corners at `min` and `max` around its middle, if
/// that can be true of one no bigger than `largest`.
fn half_size_of(min: [f32; 3], max: [f32; 3], largest: (f32, f32)) -> Option<(f32, f32)> {
    let half = |axis: usize| max[axis].max(-min[axis]);
    let (half_length, half_width) = (half(1), half(0));
    let is_likely = |half: f32, most: f32| (0.5..=most * 1.5).contains(&half);
    (is_likely(half_length, largest.0) && is_likely(half_width, largest.1)).then_some((half_length, half_width))
}

/// Half the length of this model, if the game knows it yet and it is likely for a trailer.
pub fn trailer_half_length(ctx: GameContext, registry: &NativeRegistry, model_hash: u64) -> Option<f32> {
    let (min, max) = corners(ctx, registry, model_hash)?;
    Some(max[1].max(-min[1])).filter(|half| (3.0..=9.0).contains(half))
}

/// How big this model is, or how big the largest of its kind is if the game does not know yet.
fn half_size(ctx: GameContext, registry: &NativeRegistry, model_hash: u64, craft: Craft) -> (f32, f32) {
    let largest = craft.half_size();
    corners(ctx, registry, model_hash).and_then(|(min, max)| half_size_of(min, max, largest)).unwrap_or(largest)
}

/// The two opposite corners of the box around this model.
fn corners(ctx: GameContext, registry: &NativeRegistry, model_hash: u64) -> Option<([f32; 3], [f32; 3])> {
    #[repr(C, align(16))]
    struct Corner([f32; 4]);
    let (mut min, mut max) = (Corner([0.0; 4]), Corner([0.0; 4]));
    let args = [NativeValue::U64(model_hash), NativeValue::U64(&raw mut min as u64), NativeValue::U64(&raw mut max as u64)];
    let asked = ctx.call(registry, hashes::GET_MODEL_DIMENSIONS, &args);
    // SAFETY: the native wrote both corners through the pointers above, if it knows the model.
    let ([x0, y0, z0, _], [x1, y1, z1, _]) =
        unsafe { (std::ptr::read_volatile(&raw const min).0, std::ptr::read_volatile(&raw const max).0) };
    asked.ok().map(|_| ([x0, y0, z0], [x1, y1, z1]))
}

/// Whether an aircraft can stand with its middle over ground at `middle`, for ground at `z` a point
/// `along` and `aside` of that. Its wheels need it fairly level; wings and tail only pass over it.
fn can_stand(middle: f32, (along, aside): (f32, f32), z: Option<f32>) -> bool {
    const WHEELS_WITHIN_M: f32 = 3.0;
    const UNDER_WINGS_M: f32 = 1.0;
    let Some(rise) = z.map(|z| z - middle) else {
        return false;
    };
    let from_middle = along.hypot(aside);
    if from_middle <= WHEELS_WITHIN_M {
        return rise.abs() <= 0.3 + 0.12 * from_middle;
    }
    (-4.0..=UNDER_WINGS_M).contains(&rise)
}

/// Where to try for a craft around the player: which way, and how much further off than it has to be.
/// In front of them first, and near by.
fn ways_to_look() -> impl Iterator<Item = (f32, f32)> {
    let sides = [0.0_f32, 30.0, -30.0, 60.0, -60.0, 90.0, -90.0, 135.0, -135.0, 180.0];
    [0.0, 8.0, 18.0, 30.0].into_iter().flat_map(move |further| sides.map(|side| (side.to_radians(), further)))
}

/// Near the player and clear of them: open water for a boat, and for an aircraft ground to stand on
/// with nothing over it, off the road if there is any. Else why not, for the log.
pub fn for_craft(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: Option<&Parking>,
    player: [f32; 3],
    heading_rad: f32,
    (model_hash, craft): (u64, Craft),
) -> Result<VehiclePlacement, String> {
    const CLEAR_OF_PLAYER_M: f32 = 5.0;
    /// How far up or down from the player an aircraft may be.
    const LEVEL_M: f32 = 4.0;
    let all = parking.ok_or("the ground cannot be looked at")?;
    let size = half_size(ctx, registry, model_hash, craft);
    let (vehicles, _) = all_vehicles(ctx, registry, parking);
    let ground = |at: [f32; 3], from_above: f32| {
        ground_below(ctx, &all.natives, [at[0], at[1], player[2] + from_above]).map(|(z, _)| z)
    };
    let (mut taken, mut unfit, mut on_road) = (0, 0, None);
    for (side, further) in ways_to_look() {
        let heading = heading_rad + side;
        let spot = ahead_of(player, heading, size.0 + CLEAR_OF_PLAYER_M + further);
        if blocks_vehicle_placement(ctx, spot.pos) {
            unfit += 1;
            continue;
        }
        if vehicles.is_near(spot.pos, size.0.max(size.1)) == Some(true) {
            taken += 1;
            continue;
        }
        let mut points = all_over(spot.pos, heading, size).into_iter();
        if craft == Craft::Boat {
            // Looked for from above, as water is found below where it is asked for.
            let above = player[2] + 2.0;
            let floats = |at: [f32; 3]| {
                water_at(ctx, registry, [at[0], at[1], above]).is_some_and(|z| can_float(player[2], z, ground(at, 1.0)))
            };
            match water_at(ctx, registry, [spot.pos[0], spot.pos[1], above]) {
                Some(water) if points.all(floats) => {
                    return Ok(VehiclePlacement::fixed([spot.pos[0], spot.pos[1], water + 0.5], spot.heading_deg));
                }
                _ => unfit += 1,
            }
            continue;
        }
        let middle = ground(spot.pos, SKY_M).filter(|z| (z - (player[2] - FEET_M)).abs() <= LEVEL_M);
        let (sin, cos) = heading.sin_cos();
        let stands = |middle: f32, at: [f32; 3]| {
            let (dx, dy) = (at[0] - spot.pos[0], at[1] - spot.pos[1]);
            can_stand(middle, (dy * cos - dx * sin, dx * cos + dy * sin), ground(at, SKY_M))
        };
        let Some(middle) = middle.filter(|&middle| points.all(|at| stands(middle, at))) else {
            unfit += 1;
            continue;
        };
        let place = VehiclePlacement::fixed([spot.pos[0], spot.pos[1], middle + FEET_M + 0.5], spot.heading_deg);
        if ctx.call(registry, hashes::IS_POINT_ON_ROAD, &[NativeValue::Vec3(spot.pos)]) != Ok(NativeValue::Bool(true)) {
            return Ok(place);
        }
        on_road.get_or_insert(place);
    }
    on_road.ok_or_else(|| format!("{craft:?} of {size:.1?} m each way: {taken} spots taken, {unfit} not fit"))
}

/// Where to deliver a road vehicle: a free parking space, else the side of a road. `None` if
/// neither is free, so that nothing is ever left in the middle of a road.
pub fn for_delivery(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: Option<&Parking>,
    player: [f32; 3],
    facing_rad: f32,
    model_hash: u64,
) -> Option<VehiclePlacement> {
    if let Some(bay) = find_bay(ctx, registry, parking, player, player, 3.0, FOR_DELIVERY, &mut JobSearch::default()) {
        return Some(VehiclePlacement::in_bay(bay));
    }
    let (vehicles, _) = all_vehicles(ctx, registry, parking);
    crate::gps::find_delivery_spot(ctx, registry, player, facing_rad, model_hash, &vehicles)
        .map(|(pos, heading_deg)| VehiclePlacement::at_roadside(pos, heading_deg, 3.0))
}

/// Whether a job may settle for the roadside, `away` from the venue and after looking for a
/// parking space for `looked_ms`. Sooner from near by, where everything is sure to be loaded; but
/// the marker may be well away from the venue, and the player waiting there.
fn may_use_roadside(away: f32, looked_ms: i32) -> bool {
    looked_ms >= if away <= 45.0 { 6_000 } else { 20_000 }
}

/// A job's search for somewhere to park, one look at a time.
#[derive(Debug, Clone, Copy, Default)]
pub struct JobSearch {
    since_ms: Option<i32>,
    pub looks: u32,
    /// How many vehicles there are, or `None` if only those near the player are known.
    pub vehicles: Option<usize>,
    pub rejected: Rejected,
    /// The game's own spaces: all it has loaded, or why that is unknown, and those in reach. With
    /// what the nearest is like, for the log.
    pub loaded: Option<Result<usize, &'static str>>,
    pub own_spaces: usize,
    /// How many gaps between parked cars there are as well.
    pub gaps: usize,
    /// How high what was met in the first gap that is not flat is.
    pub raised: Option<f32>,
    pub nearest: Option<Space>,
    /// Whether the roadside it settled for has a pavement beside it.
    pub beside_pavement: Option<bool>,
}

/// Where to stage a work vehicle near `venue`: a free parking space, or in the end the side of a
/// road.
#[allow(clippy::too_many_arguments)]
pub fn for_job(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: Option<&Parking>,
    venue: [f32; 3],
    player: [f32; 3],
    half_length: f32,
    search: &mut JobSearch,
    now_ms: i32,
) -> Result<VehiclePlacement, NoPlace> {
    // Some job venues themselves overlap hideouts. Keep the venue and look farther afield
    // for the vehicle so the pickup can still proceed.
    let reach = if blocks_vehicle_placement(ctx, venue) {
        Reach { radius: 140.0, ..FOR_JOB }
    } else {
        FOR_JOB
    };
    if let Some(bay) = find_bay(ctx, registry, parking, venue, player, half_length, reach, search) {
        return Ok(VehiclePlacement::in_bay(bay));
    }
    let away = distance(venue, player);
    let looked_ms = now_ms.saturating_sub(*search.since_ms.get_or_insert(now_ms));
    if !may_use_roadside(away, looked_ms) {
        return Err(NoPlace::StillLooking);
    }
    let (vehicles, _) = all_vehicles(ctx, registry, parking);
    // A road closed for works is no road to the game, so its middle passes for a roadside. A real
    // one mostly has a pavement beside it: only without any will another do, as out in the country.
    let find = |needs_pavement: bool| {
        crate::gps::find_parking_spot(ctx, registry, venue, half_length, &vehicles, |at| {
            parking.is_none_or(|parking| has_open_sky(ctx, &parking.natives, at))
                && (!needs_pavement || crate::gps::is_beside_pavement(ctx, registry, at))
        })
    };
    let beside_pavement = find(true);
    search.beside_pavement = Some(beside_pavement.is_some());
    beside_pavement.or_else(|| find(false))
    .map(|spot| VehiclePlacement::at_roadside(spot.pos, spot.heading_deg, half_length))
    .ok_or(NoPlace::NothingFree)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoPlace {
    StillLooking,
    NothingFree,
}

/// How much longer than its space a vehicle may be.
const OVERHANG_M: f32 = 2.0;

/// One of the game's own spaces, for a vehicle that fits it.
fn own_bay(space: Space, half_length: f32) -> Option<ParkingBay> {
    (half_length * 2.0 <= space.length + OVERHANG_M)
        .then_some(ParkingBay { pos: space.pos, heading_rad: space.heading_rad, half_length })
}

/// The empty places between two cars that stand in one row, side by side and a few spaces apart.
fn gaps_between(a: Standing, b: Standing, half_length: f32) -> impl Iterator<Item = ParkingBay> {
    const TYPICAL_WIDTH_M: f32 = 2.9;
    /// More than three empty ones, and it may as well be the way in.
    const MOST_SPACES_APART: u8 = 4;
    let (dx, dy) = (b.pos[0] - a.pos[0], b.pos[1] - a.pos[1]);
    let (sin, cos) = a.heading_rad.sin_cos();
    let (aside, along) = ((dx * cos + dy * sin).abs(), (dy * cos - dx * sin).abs());
    let is_row = along <= 1.3
        && (a.pos[2] - b.pos[2]).abs() <= 0.8
        && (a.heading_rad - b.heading_rad).cos().abs() >= 0.98;
    let apart = (2..=MOST_SPACES_APART)
        .filter(|&count| is_row && (2.5..=3.7).contains(&(aside / f32::from(count))))
        .min_by(|&x, &y| {
            let off = |count: u8| (aside / f32::from(count) - TYPICAL_WIDTH_M).abs();
            off(x).total_cmp(&off(y))
        })
        .unwrap_or(1);
    (1..apart).map(move |i| ParkingBay {
        pos: std::array::from_fn(|axis| {
            a.pos[axis] + (b.pos[axis] - a.pos[axis]) * f32::from(i) / f32::from(apart)
        }),
        heading_rad: a.heading_rad,
        half_length,
    })
}

/// Whether the ground at `z` is what a vehicle whose middle is at `middle` stands on. That is well
/// over a metre up for a big pickup or van.
fn is_floor_of(middle: f32, z: f32) -> bool {
    (-2.0..=0.6).contains(&(z - middle))
}

/// How far above a space to look for a roof.
const SKY_M: f32 = 15.0;

/// Whether what is met first on the way down to `floor` is `floor` itself, and not a roof.
fn is_under_sky(floor: f32, met_first: Option<f32>) -> bool {
    met_first.is_some_and(|z| z - floor <= 1.5)
}

/// Whether nothing is built over `at`, which is on the ground. Indoors there is room as well.
fn has_open_sky(ctx: GameContext, parking: &NativeRegistry, at: [f32; 3]) -> bool {
    is_under_sky(at[2], ground_below(ctx, parking, [at[0], at[1], at[2] + SKY_M]).map(|(z, _)| z))
}

/// The ground to stand on for a vehicle whose middle is at `pos`, if it is flat.
fn ground_at(ctx: GameContext, parking: &NativeRegistry, pos: [f32; 3]) -> Option<f32> {
    ground_below(ctx, parking, [pos[0], pos[1], pos[2] + 1.5])
        .filter(|&(z, up)| is_floor_of(pos[2], z) && up >= 0.97)
        .map(|(z, _)| z)
}

/// The first ground below `from`, and how level it is: 1 for flat.
fn ground_below(ctx: GameContext, parking: &NativeRegistry, from: [f32; 3]) -> Option<(f32, f32)> {
    #[repr(C, align(16))]
    struct Normal([f32; 4]);

    let mut z = f32::NAN;
    let mut normal = Normal([0.0; 4]);
    let result = ctx.call(
        parking,
        GET_GROUND_Z_AND_NORMAL,
        &[
            NativeValue::Vec3(from),
            NativeValue::U64(&raw mut z as u64),
            NativeValue::U64(&raw mut normal as u64),
        ],
    );
    // The native writes a float and an aligned vector through the out-pointers.
    let (z, up) = unsafe {
        (
            std::ptr::read_volatile(&raw const z),
            std::ptr::read_volatile(&raw const normal).0[2],
        )
    };
    (result == Ok(NativeValue::Bool(true)) && z.is_finite()).then_some((z, up))
}

const OBJECTS: i32 = 4;
const OBJECT_CLEARANCE_M: f32 = 1.7;

/// Whether `safe`, the nearest place someone can stand, is as good as at `point`. Next to a pump or
/// a wall it is pushed away.
pub(crate) fn is_room_at(point: [f32; 3], safe: [f32; 3]) -> bool {
    distance(safe, point) <= 1.0 && (safe[2] - point[2]).abs() <= 1.3
}

/// Why a likely space was not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unfit {
    Taken,
    TooSmall,
    /// Not known to be free from where the player is.
    OutOfSight,
    Ground,
    /// Something is built over it.
    Indoors,
    /// Something stands in it.
    Objects,
    NoRoom,
}

/// How many spaces were turned down for what, for the log.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rejected {
    pub taken: u8,
    pub out_of_sight: u8,
    pub too_small: u8,
    pub ground: u8,
    pub indoors: u8,
    pub objects: u8,
    pub no_room: u8,
}

impl Rejected {
    fn count(&mut self, why: Unfit) {
        let count = match why {
            Unfit::Taken => &mut self.taken,
            Unfit::OutOfSight => &mut self.out_of_sight,
            Unfit::Ground => &mut self.ground,
            Unfit::TooSmall => &mut self.too_small,
            Unfit::Indoors => &mut self.indoors,
            Unfit::Objects => &mut self.objects,
            Unfit::NoRoom => &mut self.no_room,
        };
        *count = count.saturating_add(1);
    }
}

/// Closer than the cars at either side, whatever stands there is in the gap itself.
const GAP_CLEARANCE_M: f32 = 1.2;

/// For a gap, which nobody has said is a space: seen from above it is flat, so that no wall, fence or
/// roof is in it, and nothing stands on it. Where someone could stand says nothing here: in the
/// marked bays by Taco Bomb the game has that 2.6 to 5.8 m away.
fn usable_gap(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: &NativeRegistry,
    mut gap: ParkingBay,
    raised: &mut Option<f32>,
) -> Result<ParkingBay, Unfit> {
    gap.pos[2] = ground_at(ctx, parking, gap.pos).ok_or(Unfit::Ground)?;
    for (point, is_middle) in seen_from_above(gap) {
        let met = ground_below(ctx, parking, [point[0], point[1], point[2] + SKY_M]).map(|(z, _)| z - gap.pos[2]);
        if !met.is_some_and(is_flat) {
            *raised = raised.or(met);
            return Err(if is_middle { Unfit::Indoors } else { Unfit::NoRoom });
        }
    }
    let end = gap.half_length - 0.5;
    let is_free = |offset: f32| is_free_of_objects(ctx, registry, gap.along(offset), GAP_CLEARANCE_M);
    [-end, 0.0, end].into_iter().all(is_free).then_some(gap).ok_or(Unfit::Objects)
}

/// Whether what is met `height` above the ground of a gap may be driven over: a kerb or wheel stop.
fn is_flat(height: f32) -> bool {
    (-0.5..=0.4).contains(&height)
}

/// Where to look down on a gap: its middle first, then all over it, close enough together for a wall
/// not to be missed.
fn seen_from_above(gap: ParkingBay) -> Vec<([f32; 3], bool)> {
    const STEP_M: f32 = 0.6;
    const ASIDE_M: [f32; 3] = [0.0, -0.8, 0.8];
    let (sin, cos) = gap.heading_rad.sin_cos();
    let steps = (gap.half_length / STEP_M).ceil() as i16;
    let mut points = vec![(gap.pos, true)];
    for step in -steps..=steps {
        let on_line = gap.along(gap.half_length * f32::from(step) / f32::from(steps));
        let across = ASIDE_M.map(|aside| ([on_line[0] + cos * aside, on_line[1] + sin * aside, on_line[2]], false));
        points.extend(across);
    }
    points
}

/// The game parks there, so this only asks for ground under it, sky above it and nothing left in it.
fn usable_bay(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: &NativeRegistry,
    mut bay: ParkingBay,
) -> Result<ParkingBay, Unfit> {
    bay.pos[2] = ground_at(ctx, parking, bay.pos).ok_or(Unfit::Ground)?;
    if !has_open_sky(ctx, parking, bay.pos) {
        return Err(Unfit::Indoors);
    }
    // Longer than what the game parks there, so its ends need a look as well.
    let is_long = bay.half_length > 3.0;
    let is_free = |point: [f32; 3]| is_free_of_objects(ctx, registry, point, OBJECT_CLEARANCE_M);
    let has_room = if is_long { bay.points().into_iter().all(is_free) } else { is_free(bay.pos) };
    has_room.then_some(bay).ok_or(Unfit::Objects)
}

/// Whether nothing stands at `point`, on the ground.
fn is_free_of_objects(ctx: GameContext, registry: &NativeRegistry, point: [f32; 3], clearance: f32) -> bool {
    let middle = [point[0], point[1], point[2] + 0.5];
    let args = [NativeValue::Int(OBJECTS), NativeValue::Vec3(middle), NativeValue::Float(clearance)];
    ctx.call(registry, hashes::IS_ANY_ENTITY_NEAR_POINT, &args) == Ok(NativeValue::Bool(false))
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How far around a place to look for a space, how far from the player at least, and which distance is
/// best.
#[derive(Clone, Copy)]
struct Reach {
    radius: f32,
    from_player: f32,
    ideal: f32,
}

/// Nearest to the venue.
const FOR_JOB: Reach = Reach { radius: 80.0, from_player: 6.0, ideal: 0.0 };
/// About a block away.
const FOR_DELIVERY: Reach = Reach { radius: 110.0, from_player: 18.0, ideal: 55.0 };
/// Not beside the passenger who was just dropped off.
const AFTER_RIDE: Reach = Reach { radius: 250.0, from_player: 40.0, ideal: 40.0 };

/// Where to leave a work vehicle after a ride or delivery: a free space a little way off,
/// or a spot by the road once the parking search has had time to find a bay.
pub fn after_dropoff(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: Option<&Parking>,
    dropoff: [f32; 3],
    (model_hash, half_length): (u64, f32),
    may_use_roadside: bool,
) -> Option<VehiclePlacement> {
    let search = &mut JobSearch::default();
    if let Some(bay) = find_bay(ctx, registry, parking, dropoff, dropoff, half_length, AFTER_RIDE, search) {
        return Some(VehiclePlacement::in_bay(bay));
    }
    if !may_use_roadside {
        return None;
    }
    let (vehicles, _) = all_vehicles(ctx, registry, parking);
    crate::gps::find_delivery_spot(ctx, registry, dropoff, 0.0, model_hash, &vehicles)
        .map(|(pos, heading_deg)| VehiclePlacement::at_roadside(pos, heading_deg, half_length))
}

/// A free space, as `reach` has it: one of the game's own, or a gap in a row of parked cars. One the
/// game counts as part of a road comes after all others.
#[allow(clippy::too_many_arguments)]
fn find_bay(
    ctx: GameContext,
    registry: &NativeRegistry,
    parking: Option<&Parking>,
    around: [f32; 3],
    player: [f32; 3],
    half_length: f32,
    reach: Reach,
    search: &mut JobSearch,
) -> Option<ParkingBay> {
    const ON_ROAD_COST: f32 = 1_000.0;
    let parking = parking?;
    let Parking { natives, spaces, .. } = parking;
    let Reach { radius, from_player: min_player_distance, ideal } = reach;
    let spaces = spaces.map_or(Err("list not found"), |list| list.all());
    search.loaded = Some(spaces.as_ref().map(Vec::len).map_err(|&why| why));
    let mut spaces = spaces.unwrap_or_default();
    spaces.retain(|space| distance(space.pos, around) <= radius);
    spaces.sort_by(|a, b| distance(a.pos, around).total_cmp(&distance(b.pos, around)));
    search.own_spaces = spaces.len();
    search.nearest = spaces.first().copied();
    search.rejected = Rejected::default();
    search.looks += 1;

    let (vehicles, standing) = all_vehicles(ctx, registry, Some(parking));
    search.vehicles = standing.as_ref().map(Vec::len);

    let is_off_road = |at: [f32; 3]| {
        ctx.call(registry, hashes::IS_POINT_ON_ROAD, &[NativeValue::Vec3(at)]) == Ok(NativeValue::Bool(false))
    };
    let cost = |at: [f32; 3]| (distance(at, around) - ideal).abs();
    let mut candidates = Vec::new();
    for space in spaces.into_iter().filter(|space| distance(space.pos, player) >= min_player_distance) {
        let Some(bay) = own_bay(space, half_length) else {
            search.rejected.count(Unfit::TooSmall);
            continue;
        };
        let road_cost = if is_off_road(space.pos) { 0.0 } else { ON_ROAD_COST };
        candidates.push((road_cost + cost(space.pos), bay, true));
    }
    // Cars waiting side by side on a road make no row to park in.
    let mut parked = standing.unwrap_or_default();
    parked.retain(|car| distance(car.pos, around) <= radius && is_off_road(car.pos));
    search.gaps = 0;
    search.raised = None;
    for (i, &a) in parked.iter().enumerate() {
        for gap in parked[i + 1..].iter().flat_map(|&b| gaps_between(a, b, half_length)) {
            if distance(gap.pos, player) >= min_player_distance && is_off_road(gap.pos) {
                search.gaps += 1;
                candidates.push((cost(gap.pos), gap, false));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    candidates.into_iter().find_map(|(_, bay, is_listed)| {
        if blocks_vehicle_placement(ctx, bay.pos) {
            return None;
        }
        let usable = match bay.is_taken(&vehicles) {
            Some(false) if is_listed => usable_bay(ctx, registry, natives, bay),
            Some(false) => usable_gap(ctx, registry, natives, bay, &mut search.raised),
            Some(true) => Err(Unfit::Taken),
            None => Err(Unfit::OutOfSight),
        };
        usable.map_err(|why| search.rejected.count(why)).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vehicle_moves_forward_the_way_it_faces() {
        let at = |heading| VehiclePlacement::fixed([10.0, 20.0, 5.0], heading).moved_forward(3.0).pos;
        let is_near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.01);
        assert!(is_near(at(0.0), [10.0, 23.0, 5.0]), "0 faces north");
        assert!(is_near(at(90.0), [7.0, 20.0, 5.0]), "90 faces west");
    }

    #[test]
    fn a_craft_takes_the_room_it_needs_and_not_that_of_the_largest() {
        let largest = Craft::Plane.half_size();
        let small = half_size_of([-6.7, -3.9, -1.2], [6.7, 4.4, 1.6], largest).unwrap();
        assert_eq!(small, (4.4, 6.7));
        assert_eq!(half_size_of([0.0; 3], [0.0; 3], largest), None, "not known yet");
        assert_eq!(half_size_of([f32::NAN; 3], [f32::NAN; 3], largest), None);
        assert_eq!(half_size_of([-400.0; 3], [400.0; 3], largest), None, "nonsense");
    }

    #[test]
    fn an_aircraft_stands_on_a_field_but_not_on_steps_or_in_a_wall() {
        assert!(can_stand(5.0, (2.0, 0.0), Some(5.4)), "a gentle slope");
        assert!(!can_stand(5.0, (2.0, 0.0), Some(6.0)), "a step under the wheels");
        assert!(can_stand(5.0, (0.0, 8.0), Some(5.9)) && can_stand(5.0, (0.0, 8.0), Some(3.0)), "rough under the wings");
        assert!(!can_stand(5.0, (0.0, 8.0), Some(7.5)), "a fence or a wall in the way of a wing");
        assert!(!can_stand(5.0, (0.0, 8.0), None) && !can_stand(5.0, (0.0, 8.0), Some(-9.0)), "over an edge");
    }

    #[test]
    fn a_craft_is_looked_for_in_front_first_and_then_all_around() {
        let ways: Vec<_> = ways_to_look().collect();
        assert_eq!(ways[0], (0.0, 0.0));
        assert!(ways.iter().any(|&(side, _)| side.cos() < -0.9) && ways.iter().any(|&(_, further)| further >= 30.0));
    }

    #[test]
    fn ahead_of_a_player_takes_the_heading_in_radians() {
        // A quarter turn anticlockwise from north faces west.
        let spot = ahead_of([10.0, 20.0, 1.0], std::f32::consts::FRAC_PI_2, 5.0);
        assert!((spot.pos[0] - 5.0).abs() < 1e-4 && (spot.pos[1] - 20.0).abs() < 1e-4);
        assert_eq!(spot.pos[2], 1.5);
        assert!((spot.heading_deg - 90.0).abs() < 1e-4);
    }

    #[test]
    fn the_roadside_is_taken_only_from_nearby_after_a_proper_look_for_a_space() {
        // As in the 23 Dec playtest: first look, 95 m away, with free spaces not seen yet.
        assert!(!may_use_roadside(95.0, 0));
        assert!(!may_use_roadside(80.0, 10_000));
        // Nor does anyone wait forever at a marker that is some way off.
        assert!(may_use_roadside(80.0, 20_000));
        assert!(!may_use_roadside(30.0, 0));
        assert!(may_use_roadside(30.0, 6_000));
    }

    /// Looking around with it crashed the game on 23 Dec.
    #[test]
    #[cfg(not(windows))]
    fn searching_never_asks_the_game_for_the_closest_vehicle() {
        use crate::native::{Gta6NativeCallCtx, DEALERSHIP_SLICE_NATIVES};
        use std::sync::atomic::{AtomicUsize, Ordering};
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn asked(_: *mut Gta6NativeCallCtx) {
            ASKED.fetch_add(1, Ordering::Relaxed);
        }
        unsafe extern "C" fn nothing(_: *mut Gta6NativeCallCtx) {}
        let mut registry = NativeRegistry::empty();
        for &spec in DEALERSHIP_SLICE_NATIVES {
            registry.register_handler(spec, if spec.hash == hashes::GET_CLOSEST_VEHICLE { asked } else { nothing });
        }
        let mut natives = NativeRegistry::empty();
        for &spec in DEALERSHIP_SLICE_NATIVES {
            natives.register_handler(spec, if spec.hash == hashes::GET_CLOSEST_VEHICLE { asked } else { nothing });
        }
        let parking = Parking { natives, spaces: None, traffic: None };
        let ctx = GameContext::with_hub(0x1000, std::ptr::null(), 1);
        let mut search = JobSearch::default();
        for now_ms in (0..20_000).step_by(1_000) {
            let _ = for_job(ctx, &registry, Some(&parking), [0.0; 3], [20.0, 0.0, 0.0], 3.0, &mut search, now_ms);
        }
        let _ = for_delivery(ctx, &registry, Some(&parking), [0.0; 3], 0.0, 1);
        assert_eq!(ASKED.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn there_is_no_room_where_someone_standing_there_is_pushed_aside() {
        // The petrol station on 23 Dec: nobody can stand in a pump, only a step or two away.
        assert!(!is_room_at([0.0, 0.0, 64.6], [1.6, 0.8, 64.6]));
        assert!(is_room_at([0.0, 0.0, 64.6], [0.4, 0.3, 65.0]));
        assert!(!is_room_at([0.0, 0.0, 64.6], [0.0, 0.0, 67.9]));
    }

    #[test]
    fn one_of_the_games_own_spaces_is_for_what_fits_in_it() {
        let space = Space { pos: [1.0, 2.0, 3.0], heading_rad: 0.5, length: 5.0, width: 2.4 };
        assert_eq!(own_bay(space, 3.0).unwrap().heading_rad, 0.5);
        assert!(own_bay(space, 1.2).is_some(), "a bike");
        assert!(own_bay(space, 4.5).is_none(), "a truck");
        // As the game has them by Delights Cabaret: a taxi goes in, as the game's own cars do.
        assert!(own_bay(Space { length: 4.3, width: 2.1, ..space }, 3.0).is_some());
    }

    #[test]
    fn a_space_has_open_sky_above() {
        // 23 Dec: a taxi was left on the floor of Delights Cabaret, at 6.7.
        assert!(!is_under_sky(6.7, Some(10.9)), "a roof");
        assert!(is_under_sky(6.7, Some(6.7)) && is_under_sky(6.7, Some(7.1)));
        assert!(!is_under_sky(6.7, None), "nothing known");
    }

    #[test]
    fn a_space_is_taken_by_a_car_in_it_and_not_by_its_neighbours() {
        let bay = ParkingBay { pos: [0.0, 0.0, 5.0], heading_rad: 0.0, half_length: 3.0 };
        let taken = |car: [f32; 3]| bay.is_taken(&NearbyVehicles::everywhere(vec![car]));
        assert_eq!(taken([0.3, -1.0, 5.4]), Some(true));
        assert_eq!(taken([2.4, 0.0, 5.4]), Some(false), "beside it");
        assert_eq!(taken([0.0, 5.4, 5.4]), Some(false), "nose to nose");
        assert_eq!(taken([0.0, -4.5, 5.4]), Some(true), "sticking into it");
        let van = ParkingBay { half_length: 3.7, ..bay };
        assert_eq!(van.is_taken(&NearbyVehicles::everywhere(vec![[0.0, 5.4, 5.4]])), Some(true));
    }

    #[test]
    fn empty_places_are_found_between_two_cars_of_a_row() {
        // As by Taco Bomb on 23 Dec: two marked spaces between two cars, one of them nose out.
        let west = std::f32::consts::FRAC_PI_2;
        let red = Standing { pos: [10.0, 20.0, 5.0], heading_rad: west };
        let blue = Standing { pos: [10.6, 28.7, 5.1], heading_rad: -west };
        let gaps: Vec<_> = gaps_between(red, blue, 1.2).collect();
        assert_eq!(gaps.len(), 2);
        assert!((gaps[0].pos[1] - 22.9).abs() < 0.01 && (gaps[1].pos[1] - 25.8).abs() < 0.01);
        assert!(gaps.iter().all(|gap| gap.heading_rad == west));
    }

    #[test]
    fn a_gap_is_looked_at_all_over_from_above() {
        let bay = ParkingBay { pos: [10.0, 20.0, 5.0], heading_rad: 0.0, half_length: 3.0 };
        let points = seen_from_above(bay);
        assert_eq!(points[0], (bay.pos, true));
        // A wall straight across or along it, a hand wide, cannot be stepped over.
        let gap_between = |axis: usize, from: f32, to: f32| {
            let mut at: Vec<f32> = points.iter().map(|(p, _)| p[axis]).filter(|v| (from..=to).contains(v)).collect();
            at.sort_by(f32::total_cmp);
            at.windows(2).map(|pair| pair[1] - pair[0]).fold(0.0, f32::max)
        };
        assert!(gap_between(1, 17.0, 23.0) <= 0.61 && gap_between(0, 9.2, 10.8) <= 0.81);
        assert!(points.iter().any(|(p, _)| p[1] == 17.0) && points.iter().any(|(p, _)| p[1] == 23.0));
        assert!(is_flat(0.0) && is_flat(0.15), "a wheel stop");
        assert!(!is_flat(1.2) && !is_flat(4.5) && !is_flat(-2.0), "a wall, a canopy, a ditch");
    }

    #[test]
    fn no_gap_is_seen_where_two_cars_make_no_row() {
        let car = |x: f32, y: f32, z: f32, heading_rad: f32| Standing { pos: [x, y, z], heading_rad };
        let a = car(0.0, 0.0, 5.0, 0.0);
        let none = |b: Standing| gaps_between(a, b, 3.0).next().is_none();
        assert!(none(car(2.9, 0.0, 5.0, 0.0)), "next to each other");
        assert!(none(car(0.0, 8.7, 5.0, 0.0)), "one behind the other");
        assert!(none(car(5.8, 3.0, 5.0, 0.0)), "not in line");
        assert!(none(car(5.8, 0.0, 5.0, 0.6)), "facing elsewhere");
        assert!(none(car(5.8, 0.0, 8.0, 0.0)), "on another floor");
        assert!(none(car(20.0, 0.0, 5.0, 0.0)), "too far apart");
    }

    #[test]
    fn a_boat_floats_where_the_water_is_deep_enough_and_in_reach() {
        assert!(can_float(3.0, 0.5, Some(-4.0)), "off a quay");
        assert!(can_float(1.0, 0.5, None), "too deep to tell");
        assert!(can_float(0.2, 0.5, Some(-1.5)), "standing in it");
        assert!(!can_float(1.6, 0.5, Some(0.1)), "ankle deep");
        assert!(!can_float(40.0, 0.5, Some(-9.0)), "far below a bridge");
    }

    #[test]
    fn an_aircraft_has_all_the_ground_under_it_looked_at_and_none_under_the_player() {
        for craft in [Craft::Boat, Craft::Helicopter, Craft::Plane] {
            let (half_length, half_width) = craft.half_size();
            // Facing north, from the origin.
            let spot = ahead_of([0.0; 3], 0.0, half_length + 5.0);
            let points = all_over(spot.pos, 0.0, (half_length, half_width));
            assert!(points.iter().all(|at| at[1] >= 4.99), "{craft:?} stands on the player");
            let reach = |axis: usize| points.iter().map(|at| at[axis]).fold(f32::MIN, f32::max);
            assert!((reach(0) - half_width).abs() < 0.01 && (reach(1) - 2.0 * half_length - 5.0).abs() < 0.01);
            for at in &points {
                let near = |other: &&[f32; 3]| other != &at && distance(**other, *at) <= 3.01;
                assert!(points.iter().filter(near).count() >= 2, "{craft:?} has a hole at {at:?}");
            }
        }
    }

    #[test]
    fn a_tall_vehicle_stands_on_the_ground_too() {
        assert!(is_floor_of(65.2, 64.6) && is_floor_of(65.2, 63.8), "a saloon and a big pickup");
        assert!(!is_floor_of(65.2, 61.5) && !is_floor_of(65.2, 68.5), "another storey, an awning");
    }
}
