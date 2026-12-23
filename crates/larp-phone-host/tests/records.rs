//! An app's saved records, on a real folder.

use std::fs;
use std::path::{Path, PathBuf};

use larp_phone_host::service::{HostService, Unreadable, MAX_RECORDS, MAX_RECORD_BYTES};

fn empty_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("larp_phone_records_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn host(root: &Path, names: &[&str]) -> HostService {
    let host = HostService::new();
    host.keep_records_in(root);
    for (handle, name) in (6..).zip(names) {
        assert_eq!(host.register(name, || handle), handle);
    }
    host
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() { files_under(&path) } else { vec![path] }
        })
        .collect()
}

#[test]
fn a_record_is_still_there_after_the_game_is_started_again() {
    let root = empty_dir("restart");
    let first = host(&root, &["Coffee Club"]);
    assert_eq!(first.load_record(6, "coffees"), Ok(None));
    assert!(first.save_record(6, "coffees", b"3"));

    let again = host(&root, &["Coffee Club"]);
    assert_eq!(again.load_record(6, "coffees"), Ok(Some(b"3".to_vec())));
}

#[test]
fn each_app_has_a_folder_of_its_own_whatever_it_calls_itself() {
    let base = empty_dir("folders");
    let root = base.join("sdk");
    let names = ["Coffee Club", "coffee club", "coffee-club", "..a", "../../b", "a/b", "a\\b", "CON", "Lüser"];
    let apps = host(&root, &names);
    for (handle, name) in (6..).zip(&names) {
        assert!(apps.save_record(handle, "who", name.as_bytes()), "{name}");
    }
    for (handle, name) in (6..).zip(&names) {
        assert_eq!(apps.load_record(handle, "who"), Ok(Some(name.as_bytes().to_vec())));
    }
    let files = files_under(&base);
    assert_eq!(files.len(), names.len());
    assert!(files.iter().all(|f| f.starts_with(&root)), "{files:?}");
}

#[test]
fn a_record_name_cannot_point_anywhere_else() {
    let apps = host(&empty_dir("names"), &["Coffee Club"]);
    let long = "x".repeat(33);
    for bad in ["", "..", "../x", "a/b", "a\\b", "c:", "Coffees", "coffees.bin", "caf\u{e9}", &long] {
        assert!(!apps.save_record(6, bad, b"1"), "{bad:?}");
        assert_eq!(apps.load_record(6, bad), Err(Unreadable), "{bad:?}");
    }
    assert!(apps.save_record(6, "con", b"1"), "reserved on Windows only as a whole file name");
    assert!(!apps.save_record(99, "coffees", b"1"), "no such app");
}

#[test]
fn an_app_cannot_save_without_limit() {
    let apps = host(&empty_dir("limits"), &["Coffee Club"]);
    assert!(apps.save_record(6, "big", &vec![7; MAX_RECORD_BYTES]));
    assert!(!apps.save_record(6, "big", &vec![7; MAX_RECORD_BYTES + 1]));

    for n in 1..MAX_RECORDS {
        assert!(apps.save_record(6, &format!("r{n}"), b"1"));
    }
    assert!(!apps.save_record(6, "one-too-many", b"1"));
    assert!(apps.save_record(6, "r1", b"2"), "one it already has can still be written");
}

#[test]
fn a_damaged_record_is_not_taken_for_a_missing_one() {
    let root = empty_dir("damaged");
    let apps = host(&root, &["Coffee Club"]);
    assert!(apps.save_record(6, "coffees", b"3"));
    let file = files_under(&root).pop().unwrap();
    fs::write(&file, b"rubbish").unwrap();
    assert_eq!(apps.load_record(6, "coffees"), Err(Unreadable));
}
