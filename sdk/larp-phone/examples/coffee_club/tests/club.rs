use larp_coffee_club::{Action, Club};
use larp_phone_sdk::{MoneyStatus, Unreadable, INPUT_BACK, INPUT_DOWN, INPUT_SELECT, INPUT_UP};

fn coffees(club: &Club) -> String {
    club.rows()[3].badge.clone()
}

#[test]
fn a_coffee_counts_once_it_is_paid_for() {
    let mut club = Club::new(2);
    assert_eq!(club.press(INPUT_SELECT), Some(Action::Charge(5)));
    club.asked(Some(41));
    assert_eq!(club.waiting(), Some(41));
    assert_eq!(club.press(INPUT_SELECT), None, "one at a time");
    assert!(!club.settled(MoneyStatus::Pending));
    assert_eq!(coffees(&club), "2");

    assert!(club.settled(MoneyStatus::Done), "a new coffee to save and announce");
    assert_eq!(coffees(&club), "3");
    assert_eq!(club.coffees(), 3);
    assert_eq!(club.waiting(), None);
}

#[test]
fn a_coffee_that_is_not_paid_for_says_why() {
    for (status, why) in [
        (MoneyStatus::NotEnough, "Not enough money"),
        (MoneyStatus::Blocked, "Not right now"),
        (MoneyStatus::NoBalance, "Bank is not answering"),
        (MoneyStatus::Refused, "Bank said no"),
    ] {
        let mut club = Club::new(0);
        club.press(INPUT_SELECT);
        club.asked(Some(1));
        assert!(!club.settled(status));
        assert_eq!(club.rows()[0].subtitle, why);
        assert_eq!(coffees(&club), "0");
    }
}

#[test]
fn the_buttons_move_through_the_list_and_back_closes() {
    let mut club = Club::new(0);
    assert_eq!(club.press(INPUT_DOWN), None);
    assert_eq!(club.press(INPUT_SELECT), Some(Action::Pay(2)));
    club.asked(Some(7));
    assert!(!club.settled(MoneyStatus::Done), "a payment is not a coffee");

    club.press(INPUT_DOWN);
    assert_eq!(club.press(INPUT_SELECT), Some(Action::Card("Time for a coffee?")));
    club.press(INPUT_UP);
    club.press(INPUT_UP);
    club.press(INPUT_UP);
    assert_eq!(club.selected(), 3, "goes round");
    assert_eq!(club.press(INPUT_SELECT), None);
    assert_eq!(club.press(INPUT_BACK), Some(Action::Close));
}

#[test]
fn a_record_that_cannot_be_read_is_not_written_over() {
    assert_eq!(Club::from_record(Ok(None)).record(), Some(0u32.to_le_bytes()));
    assert_eq!(Club::from_record(Ok(Some(7u32.to_le_bytes().to_vec()))).coffees(), 7);
    for bad in [Err(Unreadable), Ok(Some(b"nonsense".to_vec()))] {
        assert_eq!(Club::from_record(bad).record(), None);
    }
}

#[test]
fn the_optional_waypoint_menu_supports_set_and_clear() {
    let mut club = Club::new(0);
    assert_eq!(club.rows().len(), 4);
    club.enable_waypoint(true);
    assert_eq!(club.rows()[4].title, "Navigate to meetup");
    club.press(INPUT_UP);
    assert_eq!(club.press(INPUT_SELECT), Some(Action::ClearDestination));
    club.press(INPUT_UP);
    assert_eq!(club.press(INPUT_SELECT), Some(Action::SetDestination));
}
