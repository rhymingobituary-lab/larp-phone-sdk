use std::fs;

use larp_career_garage::jobs::JobKind;
use larp_career_garage::progress::Progress;
use larp_native::save::{SaveIdentity, SidecarStore};

#[test]
fn progression_levels_every_five_rounds_through_ten_and_persists_per_slot() {
    let mut p = Progress::new();
    assert_eq!(p.level(JobKind::Taxi), 1);
    for i in 1..=50 {
        let ch = p.complete(JobKind::Taxi);
        if i % 5 == 0 && i <= 45 {
            assert!(ch.leveled_up());
        }
    }
    assert_eq!(p.level(JobKind::Taxi), 10);
    p.set_pay_multiplier(2.5);
    p.show_job_panel = false;
    p.luser.pay_multiplier = 0.5;
    p.luser.passengers_react = false;

    let dir = std::env::temp_dir().join(format!("larp_career_prog_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let store = SidecarStore::new(&dir);
    let save = SaveIdentity { slot: 42, generation: 1 };
    p.save(&store, save, save).unwrap();

    let loaded = Progress::load(&store, save).unwrap();
    assert_eq!(loaded, p);
    let _ = fs::remove_dir_all(&dir);
}
