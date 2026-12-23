//! The phone tile follows the normal game controls to open Homestead's directory.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Back,
    Pause,
    Homestead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    SelectReleased,
    PhoneInputsReady,
    PhoneClosed,
    Paused,
}

pub(crate) trait GameControls {
    fn reached(&self, state: State) -> bool;
    fn wait_for(&self, state: State) -> bool;
    fn tap(&self, key: Key) -> bool;
}

pub(crate) fn open_homestead(game: &impl GameControls) -> Result<(), &'static str> {
    if !game.wait_for(State::SelectReleased) {
        return Err("selection key was held or the game lost focus");
    }
    if !game.reached(State::PhoneClosed) {
        if !game.wait_for(State::PhoneInputsReady) {
            return Err("the phone was still restoring its controls");
        }
        if !game.reached(State::PhoneClosed) {
            if !game.tap(Key::Back) {
                return Err("the phone Back key could not be sent");
            }
            if !game.wait_for(State::PhoneClosed) {
                return Err("the phone stayed open after Back");
            }
        }
    }
    if !game.reached(State::Paused) && (!game.tap(Key::Pause) || !game.wait_for(State::Paused)) {
        return Err("the stock pause screen was not detected");
    }
    if !game.reached(State::Paused) || !game.tap(Key::Homestead) {
        return Err("the pause menu closed or the H key could not be sent");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    struct TestControls {
        accepts_pause: bool,
        phone_inputs_ready: bool,
        phone_closed: Cell<bool>,
        paused: Cell<bool>,
        keys: RefCell<Vec<Key>>,
    }

    impl TestControls {
        fn new(accepts_pause: bool) -> Self {
            Self {
                accepts_pause,
                phone_inputs_ready: true,
                phone_closed: Cell::new(false),
                paused: Cell::new(false),
                keys: RefCell::new(Vec::new()),
            }
        }
    }

    impl GameControls for TestControls {
        fn reached(&self, state: State) -> bool {
            match state {
                State::SelectReleased => true,
                State::PhoneInputsReady => self.phone_inputs_ready,
                State::PhoneClosed => self.phone_closed.get(),
                State::Paused => self.paused.get(),
            }
        }

        fn wait_for(&self, state: State) -> bool {
            self.reached(state)
        }

        fn tap(&self, key: Key) -> bool {
            match key {
                Key::Back => {
                    assert!(self.phone_inputs_ready);
                    self.phone_closed.set(true);
                }
                Key::Pause => self.paused.set(self.accepts_pause),
                Key::Homestead => assert!(self.paused.get()),
            }
            self.keys.borrow_mut().push(key);
            true
        }
    }

    #[test]
    fn closes_phone_and_waits_for_pause_before_pressing_h() {
        let game = TestControls::new(true);
        assert_eq!(open_homestead(&game), Ok(()));
        assert_eq!(*game.keys.borrow(), [Key::Back, Key::Pause, Key::Homestead]);
    }

    #[test]
    fn leaves_h_alone_if_the_game_does_not_pause() {
        let game = TestControls::new(false);
        assert_eq!(
            open_homestead(&game),
            Err("the stock pause screen was not detected")
        );
        assert_eq!(*game.keys.borrow(), [Key::Back, Key::Pause]);
    }

    #[test]
    fn does_not_press_back_during_phone_exit_suppression() {
        let mut game = TestControls::new(true);
        game.phone_inputs_ready = false;
        assert_eq!(
            open_homestead(&game),
            Err("the phone was still restoring its controls")
        );
        assert!(game.keys.borrow().is_empty());
    }
}
