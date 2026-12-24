//! The function table as an app calls it. Only the phone and the game are stood in for.

use std::cell::RefCell;
use std::ptr;

use larp_phone_host::service::{Game, Screen};
use larp_phone_host::{larp_phone_get_api_v1, service};

#[derive(Default)]
struct Cards {
    balance: std::cell::Cell<u64>,
    posted: RefCell<Vec<String>>,
}

impl Game for Cards {
    fn set_app_open(&self, _: u8, _: bool) {}
    fn show(&self, _: u8, _: &Screen) -> bool {
        true
    }
    fn post_card(&self, title: &str, body: &str) -> bool {
        self.posted.borrow_mut().push(format!("{title}: {body}"));
        true
    }
    fn money_blocked(&self) -> bool {
        false
    }
    fn bank_balance(&self) -> Option<u64> {
        Some(self.balance.get())
    }
    fn move_money(&self, delta: i64) -> Option<u64> {
        self.balance.set(self.balance.get().checked_add_signed(delta)?);
        Some(self.balance.get())
    }
    fn is_phone_open(&self) -> bool {
        true
    }
    fn phone_focus(&self) -> larp_native::native_phone::PhoneFocus {
        larp_native::native_phone::PhoneFocus::Home
    }
    fn hold_buttons(&self, _: bool) {}
    fn log(&self, _: &str) {}
}

// One test: the table answers for one host per process.
#[test]
fn an_app_can_post_a_card_move_money_and_keep_a_record() {
    let api = unsafe { &*larp_phone_get_api_v1() };
    let root = std::env::temp_dir().join(format!("larp_phone_c_api_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    service().keep_records_in(&root);
    assert_eq!(service().register("Coffee Club", || 6), 6);
    let game = Cards::default();
    game.balance.set(100);

    let mut balance = 0;
    assert_eq!(unsafe { (api.read_bank_balance)(&mut balance) }, 0, "not read yet");

    assert_eq!(unsafe { (api.post_card)(6, c"Hello".as_ptr()) }, 1);
    assert_eq!(unsafe { (api.post_card)(6, ptr::null()) }, 0);
    let charge = unsafe { (api.request_charge)(6, 5, c"Coffee".as_ptr()) };
    service().tick(&game, 10_000);
    assert_eq!((api.poll_money)(6, charge), 2);
    service().tick(&game, 10_900);
    let tip = unsafe { (api.request_payment)(6, 2, ptr::null()) };
    service().tick(&game, 11_000);
    assert_eq!((api.poll_money)(6, tip), 2);
    assert_eq!(unsafe { (api.read_bank_balance)(&mut balance) }, 1);
    assert_eq!(balance, 97);
    assert_eq!(
        game.posted.take(),
        ["Coffee Club: Hello", "Coffee Club: Charged $5. Coffee", "Coffee Club: Paid you $2."]
    );

    let mut buf = [0u8; 4];
    let mut len = 99;
    let load = |buf: &mut [u8], len: &mut u32| unsafe {
        (api.load_record)(6, c"cups".as_ptr(), buf.as_mut_ptr(), buf.len() as u32, len)
    };
    assert_eq!(load(&mut buf, &mut len), 2, "not there yet");
    assert_eq!(len, 0);
    assert_eq!(unsafe { (api.save_record)(6, c"cups".as_ptr(), b"seven".as_ptr(), 5) }, 1);
    assert_eq!(load(&mut buf, &mut len), 3, "too small");
    assert_eq!((len, buf), (5, [0; 4]));
    let mut enough = [0u8; 8];
    assert_eq!(load(&mut enough, &mut len), 1);
    assert_eq!(&enough[..len as usize], b"seven");
    assert_eq!(unsafe { (api.save_record)(6, c"cups".as_ptr(), ptr::null(), 0) }, 1, "emptied");
    assert_eq!(load(&mut enough, &mut len), 1);
    assert_eq!(len, 0);
    assert_eq!(unsafe { (api.save_record)(6, c"../x".as_ptr(), b"1".as_ptr(), 1) }, 0);
    assert_eq!(unsafe { (api.load_record)(6, ptr::null(), ptr::null_mut(), 0, ptr::null_mut()) }, 0);
}
