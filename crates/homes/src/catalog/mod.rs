//! Catalogs of 13 homes, 20 garages (22 total parking spaces), and 420 placeable furnishings.

pub mod furniture;
pub mod garages;
pub mod homes;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn distance_to(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HomeId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GarageId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SpaceId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PropertyRef {
    Home(HomeId),
    Garage(GarageId),
}

pub struct PropertyCatalog;

impl PropertyCatalog {
    pub fn home(id: HomeId) -> Option<&'static homes::HomeSpec> {
        homes::HOMES.iter().find(|h| h.id == id)
    }

    pub fn garage(id: GarageId) -> Option<&'static garages::GarageSpec> {
        garages::GARAGES.iter().find(|g| g.id == id)
    }

    pub fn price(prop: PropertyRef) -> Option<u64> {
        match prop {
            PropertyRef::Home(id) => Self::home(id).map(|h| h.price),
            PropertyRef::Garage(id) => Self::garage(id).map(|g| g.price),
        }
    }
}
