//! Clearing the wanted level, and finding out whether that worked before saying so.

/// How often to look: about four times a second.
pub const LOOK_EVERY_TICKS: u64 = 10;
/// How many looks in a row have to find nothing. That is about four seconds, which leaves the time to
/// read along too.
const CLEAN_LOOKS: u8 = 16;
/// How many looks may still find something before it is cleared again, and how often that is done.
const LOOKS_A_TRY: u8 = 5;
const MOST_TRIES: u8 = 3;

/// The most characters the line at the bottom of the terminal has room for.
pub const LINE_COLS: usize = 38;

/// What the terminal shows meanwhile. The first try goes in by an old SSH server and a weak passphrase
/// on a key, up to the statement that stands for what is really done: the records are gone by then,
/// and the last lines are up while the game is asked about each of them.
const BREAK_IN: [&str; 8] = [
    "$ nmap -sV -p22,5432 cad.vcpd.internal",
    "22/tcp open ssh OpenSSH 8.9p1",
    "> CVE-2024-6387: sshd vulnerable",
    "$ ssh2john id_rsa > k && john k",
    "> id_rsa passphrase cracked",
    "vcpd=# DELETE FROM warrants;",
    "vcpd=# SELECT * FROM bolo; -- face?",
    "vcpd=# SELECT * FROM plates;",
];
const AGAIN: [&str; 2] = ["> replica restored the rows", "vcpd=# DROP SUBSCRIPTION cad_sync;"];

/// What one look at the police says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Clean,
    Wanted,
    /// The game did not answer everything. That is not the same as clean.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Clear it again: this is the given try.
    Clear(u8),
    Cleared,
    StillWanted,
}

/// One purge, from the first time it was cleared to the verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purge {
    tries: u8,
    looks: u8,
    clean: u8,
    not_clean: u8,
}

impl Purge {
    /// For a wanted level that has just been cleared once.
    pub const fn begun() -> Self {
        Self { tries: 1, looks: 0, clean: 0, not_clean: 0 }
    }

    /// Takes in one look. After [`Order::Cleared`] or [`Order::StillWanted`] it is over.
    pub fn look(&mut self, look: Look) -> Option<Order> {
        self.looks = self.looks.saturating_add(1);
        if look == Look::Clean {
            self.clean += 1;
            return (self.clean >= CLEAN_LOOKS).then_some(Order::Cleared);
        }
        self.clean = 0;
        self.not_clean += 1;
        if self.not_clean < LOOKS_A_TRY {
            return None;
        }
        if self.tries >= MOST_TRIES {
            return Some(Order::StillWanted);
        }
        *self = Self { tries: self.tries + 1, ..Self::begun() };
        Some(Order::Clear(self.tries))
    }

    /// What to show until the next look.
    pub fn line(&self) -> &'static str {
        const LOOKS_A_LINE: usize = CLEAN_LOOKS as usize / BREAK_IN.len();
        let line = usize::from(self.looks) / LOOKS_A_LINE;
        let checking = BREAK_IN.len() - 2;
        if self.tries == 1 {
            BREAK_IN[line.min(BREAK_IN.len() - 1)]
        } else if let Some(again) = AGAIN.get(line) {
            again
        } else {
            BREAK_IN[checking + line % 2]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn orders(looks: impl IntoIterator<Item = Look>) -> Vec<Order> {
        let mut purge = Purge::begun();
        looks.into_iter().filter_map(|look| purge.look(look)).collect()
    }

    #[test]
    fn it_is_only_called_cleared_after_enough_clean_looks_in_a_row() {
        let almost = usize::from(CLEAN_LOOKS) - 1;
        assert_eq!(orders(vec![Look::Clean; almost]), []);
        assert_eq!(orders(vec![Look::Clean; almost + 1]), [Order::Cleared]);
        let stars_come_back = [vec![Look::Clean; almost], vec![Look::Wanted], vec![Look::Clean; almost]].concat();
        assert_eq!(orders(stars_come_back), [], "it starts over");
    }

    #[test]
    fn what_the_game_does_not_answer_is_never_called_cleared() {
        assert!(!orders([Look::Unknown; 100]).contains(&Order::Cleared));
        let almost = usize::from(CLEAN_LOOKS) - 1;
        assert_eq!(orders([vec![Look::Clean; almost], vec![Look::Unknown], vec![Look::Clean; almost]].concat()), []);
    }

    #[test]
    fn it_is_cleared_again_and_then_owned_up_to() {
        assert_eq!(orders([Look::Wanted; 15]), [Order::Clear(2), Order::Clear(3), Order::StillWanted]);
    }

    #[test]
    fn a_second_try_can_still_do_it() {
        let looks = [vec![Look::Wanted; 5], vec![Look::Clean; usize::from(CLEAN_LOOKS)]].concat();
        assert_eq!(orders(looks), [Order::Clear(2), Order::Cleared]);
    }

    #[test]
    fn stars_that_come_and_go_do_not_keep_it_going_for_ever() {
        let mut purge = Purge::begun();
        let flicker = [Look::Clean, Look::Wanted].into_iter().cycle().take(200);
        let last = flicker.filter_map(|look| purge.look(look)).find(|order| !matches!(order, Order::Clear(_)));
        assert_eq!(last, Some(Order::StillWanted));
    }

    #[test]
    fn the_whole_break_in_can_be_read_along() {
        let mut purge = Purge::begun();
        let mut shown = vec![purge.line()];
        while purge.look(Look::Clean).is_none() {
            shown.push(purge.line());
        }
        shown.dedup();
        assert_eq!(shown, BREAK_IN);
    }

    #[test]
    fn another_try_says_so_instead_of_breaking_in_again() {
        let mut purge = Purge::begun();
        while purge.look(Look::Wanted) != Some(Order::Clear(2)) {}
        let mut shown = vec![purge.line()];
        while purge.look(Look::Clean).is_none() {
            shown.push(purge.line());
        }
        shown.dedup();
        assert_eq!(shown[..2], AGAIN);
        assert!(shown[2..].iter().all(|line| line.contains("SELECT")), "then it only looks");
    }

    #[test]
    fn every_line_fits_the_terminal() {
        for line in BREAK_IN.iter().chain(&AGAIN) {
            assert!(line.chars().count() <= LINE_COLS, "{line}");
        }
    }
}
