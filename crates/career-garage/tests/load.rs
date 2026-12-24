use larp_career_garage::load::{Cargo, Kind, Load, Order, Seen};

fn waiting(now_ms: i32) -> Seen {
    Seen { now_ms, is_known: true, is_ready: false, sets_on: 0, can_load: true }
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
    assert_eq!(load.step(&Seen { sets_on: 1, ..waiting(900) }), Some(Order::On(flatbed(4))));
    assert_eq!(load.wanted(), None, "nothing more to ask the game");
    assert_eq!(load.step(&Seen { sets_on: 1, ..waiting(920) }), None);
}

#[test]
fn a_load_is_put_on_only_while_it_can_be() {
    let mut load = Load::for_job(0, 0);
    let moving = Seen { is_ready: true, can_load: false, ..waiting(0) };
    assert_eq!(load.step(&moving), None);
    assert_eq!(load.step(&Seen { can_load: true, now_ms: 50, ..moving }), Some(Order::Put(flatbed(1))));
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
}

#[test]
fn one_that_shows_late_still_counts_for_the_one_that_takes_its_place() {
    let mut load = Load::for_job(1, 0);
    let ready = |now_ms, sets_on| Seen { is_ready: true, sets_on, ..waiting(now_ms) };
    assert_eq!(load.step(&ready(0, 2)), Some(Order::Put(container(1))), "two sets of its own");
    assert_eq!(load.step(&ready(5_000, 2)), None);
    // The first shows by now, and the game keeps one set at most from scripts.
    assert_eq!(load.step(&ready(6_000, 3)), Some(Order::Put(container(2))));
    assert_eq!(load.step(&ready(6_020, 3)), Some(Order::On(container(2))));
}

#[test]
fn one_that_was_ready_all_along_is_not_dropped_for_the_wait() {
    let mut load = Load::for_job(0, 0);
    load.step(&waiting(0));
    load.step(&Seen { is_ready: true, can_load: false, ..waiting(60_000) });
    load.step(&waiting(60_020));
    assert_eq!(load.wanted(), Some(flatbed(1)));
}
