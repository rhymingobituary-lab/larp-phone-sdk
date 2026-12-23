//! Five career job definitions (Taxi, Food, Mail, Truck, Car Delivery).

pub mod car_delivery;
pub mod food;
pub mod mail;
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
    Food = 1,
    Mail = 2,
    Truck = 3,
    CarDelivery = 4,
}

impl JobKind {
    pub const ALL: [Self; 5] = [
        Self::Taxi,
        Self::Food,
        Self::Mail,
        Self::Truck,
        Self::CarDelivery,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Taxi => "Taxi Driver",
            Self::Food => "Food Delivery",
            Self::Mail => "Mail Carrier",
            Self::Truck => "Truck Driver",
            Self::CarDelivery => "Car Delivery",
        }
    }

    /// Whether the player carries the goods to the customer's door on foot.
    pub const fn is_hand_delivered(self) -> bool {
        matches!(self, Self::Food)
    }

    pub const fn outfit_id(self) -> &'static str {
        match self {
            Self::Taxi => "outfit_taxi_driver",
            Self::Food => "outfit_food_courier",
            Self::Mail => "outfit_mail_carrier",
            Self::Truck => "outfit_truck_hauler",
            Self::CarDelivery => "outfit_valet_driver",
        }
    }

    /// Verified GTA VI 1.0.2.1 company vehicle hash (64-bit MurmurHash3) where applicable.
    pub const fn company_vehicle_hash(self) -> Option<u64> {
        match self {
            Self::Taxi => Some(0xBF0A_70C5_2349_C98F), // stanierg2
            Self::Food => Some(0xBCAF_15C8_4573_7BDD), // vivanite
            Self::Mail => Some(0x5003_005B_5D44_2414), // bobcatxl
            Self::Truck => Some(0x81BD_C927_EE9C_8D03), // bison
            Self::CarDelivery => None, // uses customer vehicle
        }
    }

    /// What the job is said to pay. The rest of it goes on [`Self::base_pay`]'s "vehicle rental fee".
    pub const fn listed_pay(self) -> u64 {
        match self {
            Self::Taxi => 450,
            Self::Food => 380,
            Self::Mail => 320, // per stop
            Self::Truck => 1_850,
            Self::CarDelivery => 920,
        }
    }

    /// What is left of [`Self::listed_pay`]. Low, as gig work is: food goes round the corner for the least, a taxi goes across town for a
    /// little more, and WageSlave's longer jobs pay better.
    pub const fn base_pay(self) -> u64 {
        match self {
            Self::Taxi => 45,
            Self::Food => 25,
            Self::Mail => 30, // per stop x 4 stops = 120 per round
            Self::Truck => 400,
            Self::CarDelivery => 150,
        }
    }

    pub const fn time_limit_secs(self) -> u32 {
        match self {
            Self::Taxi => 240,
            Self::Food => 150,
            Self::Mail => 240,
            Self::Truck => 360,
            Self::CarDelivery => 210,
        }
    }
}
