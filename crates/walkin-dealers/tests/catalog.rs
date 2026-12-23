use larp_walkin_dealers::catalog::{BOATS_AND_AIRCRAFT, DealerCatalog, DealerId, Point, VehicleClass, VERIFIED_VEHICLES};
use larp_walkin_dealers::stands::{ObservedVehicle, StandScan};

#[test]
fn catalog_validates_unique_stands_and_filters_by_brand_and_class() {
    let cat = DealerCatalog::default_leonida();
    cat.validate().expect("default Leonida catalog must validate");
    assert!(cat.dealers().len() >= 6);
    assert!(VERIFIED_VEHICLES.len() >= 35);

    // Nearby lookup returns closest dealer first (Whisler Motorsport in Port Gellhorn).
    let near = cat.nearby(Point::new(-6405.0, 2613.0, 17.1), 50.0);
    assert_eq!(near, vec![DealerId(1)]);

    // Nearest lookup works from anywhere on the map.
    let nearest_keys = cat.nearest(Point::new(-3100.0, -6600.0, 2.4)).unwrap();
    assert_eq!(nearest_keys.id, DealerId(6));
    assert_eq!(nearest_keys.code, "coastal_auto_care");

    // Brand and class filtering.
    let pfister_sports = cat.filter(Some("pfister"), Some(VehicleClass::Sports));
    assert!(pfister_sports.len() >= 2);
    assert!(pfister_sports.iter().all(|v| v.brand == "Pfister" && v.class == VehicleClass::Sports));

    // Reject duplicate dealer IDs.
    let dup = vec![cat.dealers()[0], cat.dealers()[0]];
    assert!(DealerCatalog::from_parts(dup, VERIFIED_VEHICLES.to_vec()).is_err());
}

#[test]
fn cars_this_game_version_does_not_contain_are_not_for_sale() {
    // Named in the game's code, but their models never load (tornado4 failed three times in game).
    let missing = [0x3643_ADDE_93BE_E9D4, 0xEFB6_6E4C_27A5_07ED, 0x0088_A113_3A09_3AAD, 0x76E8_A9BA_E0C0_7D92];
    for hash in missing {
        assert!(VERIFIED_VEHICLES.iter().all(|v| v.model_hash != hash), "{hash:#x} is for sale");
    }
    // The game itself said it has no Jetmax and no Annihilator, and the Airmule is a train.
    for hash in [0x71C4_65A1_4056_5342, 0x1D27_91CE_E56C_976B, 0x36D5_B35F_2DB4_DECF] {
        assert!(BOATS_AND_AIRCRAFT.iter().all(|v| v.model_hash != hash), "{hash:#x} is for sale");
    }
}

#[test]
fn stand_scan_picks_intended_display_car_and_ignores_moving_traffic() {
    let cat = DealerCatalog::default_leonida();
    let dealer = *cat.dealer(DealerId(1)).unwrap();
    let player_pos = Point::new(-6406.0, 2615.1, 17.1);

    let comet_hash = cat.filter(Some("Pfister"), Some(VehicleClass::Sports))[0].model_hash;
    let banshee_hash = cat.filter(Some("Bravado"), Some(VehicleClass::Sports))[0].model_hash;
    let thrax_hash = cat.filter(Some("Truffade"), Some(VehicleClass::Super))[0].model_hash;

    let observed = [
        // Moving traffic car right next to the player -> MUST be ignored.
        ObservedVehicle {
            handle: 10,
            model_hash: thrax_hash,
            position: Point::new(-6405.5, 2615.1, 17.1),
            speed_mps: 6.0,
            has_driver: true,
        },
        // Stationary display car #1 at 3.2m away.
        ObservedVehicle {
            handle: 20,
            model_hash: banshee_hash,
            position: Point::new(-6402.8, 2615.1, 17.1),
            speed_mps: 0.0,
            has_driver: false,
        },
        // Stationary display car #2 at 1.4m away -> MUST be selected.
        ObservedVehicle {
            handle: 21,
            model_hash: comet_hash,
            position: Point::new(-6404.6, 2615.1, 17.1),
            speed_mps: 0.0,
            has_driver: false,
        },
    ];

    let selected = StandScan::select(&cat, &dealer, player_pos, &observed)
        .expect("should select closer stationary display car");
    assert_eq!(selected.handle, 21);
    assert_eq!(selected.offer.model_hash, comet_hash);
}
