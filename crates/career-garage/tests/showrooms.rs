use std::collections::HashSet;

use larp_career_garage::showrooms::{
    RealDate, Showroom, ShowroomId, VehicleDomain, SHOWROOMS, WATER_AND_AIR_CATALOG,
};

#[test]
fn three_showrooms_rotate_eight_unique_cars_stably_per_day_and_include_boats_aircraft() {
    assert_eq!(SHOWROOMS.len(), 3);
    let d1 = RealDate { year: 2026, month: 12, day: 21 };
    let d2 = RealDate { year: 2026, month: 12, day: 22 };

    for &sr in &[
        ShowroomId::ViceCityCasinoLot,
        ShowroomId::LeonidaAutoWorld,
        ShowroomId::WhislerMotorsport,
    ] {
        let stock_a = Showroom::stock(sr, d1);
        let stock_b = Showroom::stock(sr, d1);
        assert_eq!(stock_a, stock_b, "same day rotation must be stable across relaunches");
        let unique: HashSet<u64> = stock_a.iter().map(|v| v.model_hash).collect();
        assert_eq!(unique.len(), 8);

        let next_day = Showroom::stock(sr, d2);
        assert_ne!(stock_a, next_day, "next day should rotate showroom stock");
    }

    assert!(WATER_AND_AIR_CATALOG.iter().any(|v| v.domain == VehicleDomain::Boat));
    assert!(WATER_AND_AIR_CATALOG.iter().any(|v| v.domain == VehicleDomain::Helicopter));
    assert!(WATER_AND_AIR_CATALOG.iter().any(|v| v.domain == VehicleDomain::Plane));
}

#[test]
fn real_dates_come_from_the_system_clock() {
    use larp_career_garage::showrooms::RealDate;
    let date = |y, m, d| RealDate { year: y, month: m, day: d };
    assert_eq!(RealDate::from_unix_secs(0), date(1970, 1, 1));
    assert_eq!(RealDate::from_unix_secs(951_782_400), date(2000, 2, 29));
    assert_eq!(RealDate::from_unix_secs(1_798_761_599), date(2026, 12, 31));
    assert_eq!(RealDate::from_unix_secs(1_798_761_600), date(2027, 1, 1));
}
