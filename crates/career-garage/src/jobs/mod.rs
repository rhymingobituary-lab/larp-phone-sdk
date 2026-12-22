//! Five career job definitions (Taxi, Pizza, Mail, Truck, Car Delivery).

pub mod car_delivery;
pub mod mail;
pub mod pizza;
pub mod taxi;
pub mod truck;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum JobKind {
    Taxi = 0,
    Pizza = 1,
    Mail = 2,
    Truck = 3,
    CarDelivery = 4,
}

impl JobKind {
    pub const ALL: [Self; 5] = [
        Self::Taxi,
        Self::Pizza,
        Self::Mail,
        Self::Truck,
        Self::CarDelivery,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Taxi => "Taxi Driver",
            Self::Pizza => "Pizza Delivery",
            Self::Mail => "Mail Carrier",
            Self::Truck => "Truck Driver",
            Self::CarDelivery => "Car Delivery",
        }
    }

    pub const fn outfit_id(self) -> &'static str {
        match self {
            Self::Taxi => "outfit_taxi_driver",
            Self::Pizza => "outfit_pizza_courier",
            Self::Mail => "outfit_mail_carrier",
            Self::Truck => "outfit_truck_hauler",
            Self::CarDelivery => "outfit_valet_driver",
        }
    }

    /// Verified GTA VI 1.0.2.1 company vehicle hash (64-bit MurmurHash3) where applicable.
    pub const fn company_vehicle_hash(self) -> Option<u64> {
        match self {
            Self::Taxi => Some(0xBF0A_70C5_2349_C98F), // stanierg2
            Self::Pizza => Some(0x10D3_23D5_55AC_74DB), // sanchez
            Self::Mail => Some(0x5003_005B_5D44_2414), // bobcatxl
            Self::Truck => Some(0x81BD_C927_EE9C_8D03), // bison
            Self::CarDelivery => None, // uses customer vehicle
        }
    }

    pub const fn base_pay(self) -> u64 {
        match self {
            Self::Taxi => 450,
            Self::Pizza => 380,
            Self::Mail => 320, // per stop x 4 stops = 1,280 per round
            Self::Truck => 1_850,
            Self::CarDelivery => 920,
        }
    }

    pub const fn time_limit_secs(self) -> u32 {
        match self {
            Self::Taxi => 180,
            Self::Pizza => 150,
            Self::Mail => 240,
            Self::Truck => 360,
            Self::CarDelivery => 210,
        }
    }
}
