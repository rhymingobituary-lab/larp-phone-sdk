use larp_career_garage::load::{Cargo, Kind, Load, Order, Seen};
use larp_native::prop_set::name_hash;

fn waiting(now_ms: i32) -> Seen {
    Seen { now_ms, is_known: true, is_ready: false, is_on: false, has_stopped: true }
}

fn flatbed(number: u32) -> Cargo {
    Cargo { kind: Kind::Flatbed, number }
}

fn container(number: u32) -> Cargo {
    Cargo { kind: Kind::Container, number }
}

#[test]
fn the_first_job_has_a_loaded_flatbed_and_the_next_a_container() {
    let kinds: Vec<_> = (0..4).map(|jobs_before| Load::for_job(jobs_before, 0).wanted().unwrap().kind).collect();
    assert_eq!(kinds, [Kind::Flatbed, Kind::Container, Kind::Flatbed, Kind::Container]);
    assert_eq!(Load::for_job(0, 27).wanted(), Some(flatbed(3)), "the seed picks which, within what there is");
    assert_eq!(Load::for_job(1, 27).wanted(), Some(container(28)));
}

#[test]
fn a_load_goes_on_once_the_game_has_it() {
    let mut load = Load::for_job(0, 3);
    assert_eq!(load.step(&waiting(0)), None);
    assert_eq!(load.step(&Seen { is_ready: true, ..waiting(500) }), Some(Order::Put(flatbed(4))));
    assert_eq!(load.step(&Seen { is_ready: true, ..waiting(520) }), None, "only put on once");
    assert_eq!(load.step(&Seen { is_on: true, ..waiting(900) }), Some(Order::On(flatbed(4))));
    assert_eq!(load.wanted(), None, "nothing more to ask the game");
    assert_eq!(load.step(&Seen { is_on: true, ..waiting(920) }), None);
}

#[test]
fn a_load_is_never_put_on_a_trailer_that_moves() {
    let mut load = Load::for_job(0, 0);
    let moving = Seen { is_ready: true, has_stopped: false, ..waiting(0) };
    assert_eq!(load.step(&moving), None);
    assert_eq!(load.step(&Seen { has_stopped: true, now_ms: 50, ..moving }), Some(Order::Put(flatbed(1))));
}

#[test]
fn one_the_game_does_not_know_gives_way_to_the_next() {
    let mut load = Load::for_job(0, 24);
    assert_eq!(load.wanted(), Some(flatbed(25)));
    assert_eq!(load.step(&Seen { is_known: false, ..waiting(0) }), None);
    assert_eq!(load.wanted(), Some(flatbed(1)), "round to the first");
}

#[test]
fn one_that_does_not_come_or_does_not_show_gives_way_to_the_next() {
    let mut never_comes = Load::for_job(0, 0);
    never_comes.step(&waiting(0));
    never_comes.step(&waiting(10_000));
    assert_eq!(never_comes.wanted(), Some(flatbed(2)));

    let mut never_shows = Load::for_job(0, 0);
    assert_eq!(never_shows.step(&Seen { is_ready: true, ..waiting(0) }), Some(Order::Put(flatbed(1))));
    assert_eq!(never_shows.step(&waiting(4_900)), None);
    never_shows.step(&waiting(5_000));
    assert_eq!(never_shows.wanted(), Some(flatbed(2)));
}

#[test]
fn a_container_that_cannot_be_had_gives_way_to_a_flatbed_load() {
    let mut unknown = Load::for_job(1, 0);
    for i in 0..30 {
        assert_eq!(unknown.wanted().map(|cargo| cargo.kind), Some(Kind::Container));
        assert_eq!(unknown.step(&Seen { is_known: false, ..waiting(i) }), None);
    }
    assert_eq!(unknown.wanted().map(|cargo| cargo.kind), Some(Kind::Flatbed));

    let mut never_shows = Load::for_job(1, 0);
    let mut now_ms = 0;
    for _ in 0..2 {
        assert!(matches!(never_shows.step(&Seen { is_ready: true, ..waiting(now_ms) }), Some(Order::Put(_))));
        now_ms += 5_000;
        assert_eq!(never_shows.step(&waiting(now_ms)), None);
    }
    assert_eq!(never_shows.wanted().map(|cargo| cargo.kind), Some(Kind::Flatbed), "not all thirty in turn");
}

#[test]
fn the_trailer_stays_empty_if_the_game_knows_none_or_takes_too_long() {
    for jobs_before in [0, 1] {
        let mut unknown = Load::for_job(jobs_before, 7);
        let orders: Vec<_> = (0..200).filter_map(|i| unknown.step(&Seen { is_known: false, ..waiting(i) })).collect();
        assert_eq!(orders, [Order::LeaveEmpty]);
        assert_eq!(unknown.wanted(), None);

        let mut slow = Load::for_job(jobs_before, 7);
        let orders: Vec<_> = (0..200).filter_map(|i| slow.step(&waiting(i * 1_000))).collect();
        assert_eq!(orders, [Order::LeaveEmpty]);
    }
}

#[test]
fn loads_have_the_names_the_game_gives_them() {
    assert_eq!(flatbed(1).name(), "veh_ps_trailers_amb_ext_cargo01");
    assert_eq!(flatbed(25).name(), "veh_ps_trailers_amb_ext_cargo25");
    assert_eq!(container(30).name(), "veh_ps_trailers_container_amb_ext_cargo30");
    // Known from the game's own scripts.
    assert_eq!(name_hash("Mammatus_mis_bank_heist_weapons_explosives_preset2"), 0x3B7F_2B61);
}
