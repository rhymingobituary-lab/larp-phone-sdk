//! The host, the C header and the Rust client describe the same memory and use the same numbers.

use std::mem::{offset_of, size_of};

use larp_native::native_phone as native;
use larp_phone_host as host;
use larp_phone_host::service::{self, MoneyStatus, WaypointStatus};
use larp_phone_sdk as client;

/// What the host, the client and the header each say, as `name value` lines in one order.
macro_rules! table {
    ($($field:ident),+) => {
        fn host_fields() -> Vec<String> {
            vec![$(format!("{} {}", stringify!($field), offset_of!(host::LarpPhoneApiV1, $field))),+]
        }
        fn client_fields() -> Vec<String> {
            vec![$(format!("{} {}", stringify!($field), offset_of!(client::LarpPhoneApiV1, $field))),+]
        }
        #[cfg(unix)]
        fn c_fields() -> String {
            [$(format!("FIELD(LarpPhoneApiV1, {});\n", stringify!($field))),+].concat()
        }
    };
}

table!(
    abi_version, struct_size, canvas_width, canvas_height, icon_size, safe_top_px, is_ready,
    is_phone_open, is_app_open, register_app, poll_launch, set_app_open, poll_input,
    upload_screen_rgba, render_list_screen, render_splash_screen, post_card, read_bank_balance,
    request_charge, request_payment, poll_money, save_record, load_record
);

/// The screen descriptions apps hand over, field by field.
macro_rules! screens {
    ($($module:ident :: $type:ident { $($field:ident),+ })+) => {
        fn host_screens() -> Vec<String> {
            let mut all = Vec::new();
            $($(all.push(format!("{}.{} {}", stringify!($type), stringify!($field), offset_of!($module::$type, $field)));)+)+
            all
        }
        fn client_screens() -> Vec<String> {
            let mut all = Vec::new();
            $($(all.push(format!("{}.{} {}", stringify!($type), stringify!($field), offset_of!(client::$type, $field)));)+)+
            all
        }
        #[cfg(unix)]
        fn c_screens() -> String {
            let mut all = String::new();
            $($(all.push_str(&format!(
                "printf(\"{0}.{1} %zu\\n\", offsetof({0}, {1}));\n",
                stringify!($type),
                stringify!($field)
            ));)+)+
            all
        }
    };
}

screens! {
    native::LarpPhoneRowC { title, subtitle, badge, enabled }
    native::LarpPhoneListC {
        title, accent_top_rgb, accent_bottom_rgb, bank_balance, show_bank, tabs, tab_count,
        active_tab, rows, row_count, selected_index
    }
    native::LarpPhoneSplashC {
        word_a, word_b, tagline, accent_top_rgb, accent_bottom_rgb, bright_splash
    }
    host::LarpPhoneWaypointV1 {
        abi_version, struct_size, is_available, set_destination, clear_destination, poll_destination
    }
}

#[test]
fn the_rust_client_lays_the_table_out_as_the_host_does() {
    assert_eq!(client_screens(), host_screens());
    assert_eq!(client_fields(), host_fields());
    assert_eq!(size_of::<client::LarpPhoneApiV1>(), size_of::<host::LarpPhoneApiV1>());
    // Every pointer-sized field is in the list above.
    assert_eq!(size_of::<host::LarpPhoneApiV1>(), 6 * 4 + 17 * size_of::<usize>());
    assert_eq!(size_of::<client::LarpPhoneListC>(), size_of::<native::LarpPhoneListC>());
    assert_eq!(size_of::<client::LarpPhoneRowC>(), size_of::<native::LarpPhoneRowC>());
    assert_eq!(size_of::<client::LarpPhoneSplashC>(), size_of::<native::LarpPhoneSplashC>());
    assert_eq!(size_of::<client::LarpPhoneWaypointV1>(), size_of::<host::LarpPhoneWaypointV1>());
    let extension = unsafe { &*host::larp_phone_get_waypoint_v1() };
    assert_eq!(extension.struct_size as usize, size_of::<client::LarpPhoneWaypointV1>());
    assert_eq!(extension.abi_version, 1);
    assert_eq!((extension.is_available)(), 0, "no running game");
    assert_eq!((extension.set_destination)(6, 100.0, 200.0, 5.0), 0);
    assert_eq!((extension.clear_destination)(6), 0);
}

#[test]
fn apps_built_before_the_additions_still_find_everything() {
    assert_eq!(offset_of!(host::LarpPhoneApiV1, is_ready), 24);
    assert_eq!(offset_of!(host::LarpPhoneApiV1, render_splash_screen), 24 + 9 * size_of::<usize>());
    assert_eq!(offset_of!(host::LarpPhoneApiV1, post_card), 24 + 10 * size_of::<usize>());
}

fn numbers() -> Vec<(&'static str, u64, u64)> {
    let money = |status: MoneyStatus| status as u64;
    vec![
        ("LARP_PHONE_ABI_VERSION", host::LARP_PHONE_ABI_VERSION.into(), client::LARP_PHONE_ABI_VERSION.into()),
        ("LARP_PHONE_MONEY_UNKNOWN", money(MoneyStatus::Unknown), client::MoneyStatus::Unknown as u64),
        ("LARP_PHONE_MONEY_PENDING", money(MoneyStatus::Pending), client::MoneyStatus::Pending as u64),
        ("LARP_PHONE_MONEY_DONE", money(MoneyStatus::Done), client::MoneyStatus::Done as u64),
        ("LARP_PHONE_MONEY_NOT_ENOUGH", money(MoneyStatus::NotEnough), client::MoneyStatus::NotEnough as u64),
        ("LARP_PHONE_MONEY_BLOCKED", money(MoneyStatus::Blocked), client::MoneyStatus::Blocked as u64),
        ("LARP_PHONE_MONEY_NO_BALANCE", money(MoneyStatus::NoBalance), client::MoneyStatus::NoBalance as u64),
        ("LARP_PHONE_MONEY_REFUSED", money(MoneyStatus::Refused), client::MoneyStatus::Refused as u64),
        ("LARP_PHONE_WAYPOINT_UNKNOWN", WaypointStatus::Unknown as u64, client::WaypointStatus::Unknown as u64),
        ("LARP_PHONE_WAYPOINT_PENDING", WaypointStatus::Pending as u64, client::WaypointStatus::Pending as u64),
        ("LARP_PHONE_WAYPOINT_DONE", WaypointStatus::Done as u64, client::WaypointStatus::Done as u64),
        ("LARP_PHONE_WAYPOINT_BLOCKED", WaypointStatus::Blocked as u64, client::WaypointStatus::Blocked as u64),
        ("LARP_PHONE_WAYPOINT_BUSY", WaypointStatus::Busy as u64, client::WaypointStatus::Busy as u64),
        ("LARP_PHONE_WAYPOINT_REFUSED", WaypointStatus::Refused as u64, client::WaypointStatus::Refused as u64),
        ("LARP_PHONE_MAX_MONEY", service::MAX_MONEY.into(), client::MAX_MONEY.into()),
        ("LARP_PHONE_LOAD_FAILED", host::LOAD_FAILED.into(), client::LOAD_FAILED.into()),
        ("LARP_PHONE_LOAD_OK", host::LOAD_OK.into(), client::LOAD_OK.into()),
        ("LARP_PHONE_LOAD_NOT_FOUND", host::LOAD_NOT_FOUND.into(), client::LOAD_NOT_FOUND.into()),
        ("LARP_PHONE_LOAD_TOO_SMALL", host::LOAD_TOO_SMALL.into(), client::LOAD_TOO_SMALL.into()),
        ("LARP_PHONE_MAX_RECORD_BYTES", service::MAX_RECORD_BYTES as u64, client::MAX_RECORD_BYTES as u64),
        ("LARP_PHONE_INPUT_UP", native::LARP_PHONE_INPUT_UP.into(), client::INPUT_UP.into()),
        ("LARP_PHONE_INPUT_DOWN", native::LARP_PHONE_INPUT_DOWN.into(), client::INPUT_DOWN.into()),
        ("LARP_PHONE_INPUT_LEFT", native::LARP_PHONE_INPUT_LEFT.into(), client::INPUT_LEFT.into()),
        ("LARP_PHONE_INPUT_RIGHT", native::LARP_PHONE_INPUT_RIGHT.into(), client::INPUT_RIGHT.into()),
        ("LARP_PHONE_INPUT_TAB_PREV", native::LARP_PHONE_INPUT_TAB_PREV.into(), client::INPUT_TAB_PREV.into()),
        ("LARP_PHONE_INPUT_TAB_NEXT", native::LARP_PHONE_INPUT_TAB_NEXT.into(), client::INPUT_TAB_NEXT.into()),
        ("LARP_PHONE_INPUT_SELECT", native::LARP_PHONE_INPUT_SELECT.into(), client::INPUT_SELECT.into()),
        ("LARP_PHONE_INPUT_BACK", native::LARP_PHONE_INPUT_BACK.into(), client::INPUT_BACK.into()),
    ]
}

#[test]
fn the_rust_client_uses_the_hosts_numbers() {
    for (name, host, client) in numbers() {
        assert_eq!(client, host, "{name}");
    }
}

/// Compiles the header with the system's C compiler and asks it. Pointers and integers are the same
/// sizes here as on 64-bit Windows for every type in the header.
#[cfg(all(unix, target_pointer_width = "64"))]
#[test]
fn the_c_header_lays_the_table_out_as_the_host_does() {
    use std::process::Command;

    let dir = std::env::temp_dir().join(format!("larp_phone_layout_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let include = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdk/larp-phone/include");
    let values: String = numbers()
        .iter()
        .map(|(name, ..)| format!("printf(\"{name} %llu\\n\", (unsigned long long){name});\n"))
        .collect();
    let program = format!(
        "#include <stdio.h>\n#include \"larp_phone.h\"\n\
         #define FIELD(type, field) printf(#field \" %zu\\n\", offsetof(type, field))\n\
         int main(void) {{\n{}{}{}\
         printf(\"sizes %zu %zu %zu %zu %zu\\n\", sizeof(LarpPhoneApiV1), sizeof(LarpPhoneListC), \
         sizeof(LarpPhoneRowC), sizeof(LarpPhoneSplashC), sizeof(LarpPhoneWaypointV1));\nreturn 0;\n}}\n",
        c_fields(),
        values,
        c_screens()
    );
    let source = dir.join("layout.c");
    let binary = dir.join("layout");
    std::fs::write(&source, program).unwrap();
    let built = Command::new("cc")
        .args(["-std=c99", "-Wall", "-Werror", "-I", include])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("a C compiler");
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));

    let said = String::from_utf8(Command::new(&binary).output().unwrap().stdout).unwrap();
    let mut expected = host_fields();
    expected.extend(numbers().iter().map(|(name, value, _)| format!("{name} {value}")));
    expected.extend(host_screens());
    expected.push(format!(
        "sizes {} {} {} {} {}",
        size_of::<host::LarpPhoneApiV1>(),
        size_of::<native::LarpPhoneListC>(),
        size_of::<native::LarpPhoneRowC>(),
        size_of::<native::LarpPhoneSplashC>(),
        size_of::<host::LarpPhoneWaypointV1>(),
    ));
    assert_eq!(said.lines().collect::<Vec<_>>(), expected);
}
