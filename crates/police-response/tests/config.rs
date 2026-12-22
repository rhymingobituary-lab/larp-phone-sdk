use larp_police_response::config::{Category, Config};

#[test]
fn default_config_delays_gang_spots_360s_and_keeps_five_others_vanilla() {
    let cfg = Config::default();
    assert_eq!(cfg.delay_for(Category::Gang), Some(360));
    assert_eq!(cfg.delay_for(Category::Petty), None);
    assert_eq!(cfg.delay_for(Category::Store), None);
    assert_eq!(cfg.delay_for(Category::Jewelry), None);
    assert_eq!(cfg.delay_for(Category::Vehicle), None);
    assert_eq!(cfg.delay_for(Category::Heist), None);
    assert!(!cfg.debug_cue);
}

#[test]
fn invalid_config_fails_open_to_vanilla() {
    let bad = "gang_spots = 9999\nunknown_key = 10";
    assert!(Config::parse(bad).is_err());
    let fallback = Config::parse_or_vanilla(bad);
    assert_eq!(fallback, Config::vanilla());
}
