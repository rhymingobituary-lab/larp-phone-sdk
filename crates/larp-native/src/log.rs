//! Lightweight per-mod append-only file logger for isolated game diagnostics.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::ui::ModNamespace;

/// Simple line-buffered diagnostic logger that never panics on I/O failure.
pub struct ModLogger {
    name: &'static str,
    file: Mutex<Option<std::fs::File>>,
    path: PathBuf,
}

impl ModLogger {
    /// Opens `<log_root>/<namespace>.log` (creating parent folders if needed).
    /// Prefers `LARP_SANDBOX_LOG_DIR`, then `%LOCALAPPDATA%/larp/sandbox-logs`, then temp dir.
    pub fn open(namespace: ModNamespace) -> Self {
        Self::open_named(namespace.as_str())
    }

    /// For a mod that has no namespace on the shared hub.
    pub fn open_named(name: &'static str) -> Self {
        let dir = resolve_log_dir();
        let _ = fs::create_dir_all(&dir);
        let path = dir.join(format!("{name}.log"));
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        Self {
            name,
            file: Mutex::new(file),
            path,
        }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn info(&self, msg: &str) {
        self.write_line("INFO", msg);
    }

    pub fn warn(&self, msg: &str) {
        self.write_line("WARN", msg);
    }

    fn write_line(&self, level: &str, msg: &str) {
        if let Ok(mut guard) = self.file.lock() {
            if let Some(f) = guard.as_mut() {
                let _ = writeln!(f, "[{}][{}] {}", self.name, level, msg);
                let _ = f.flush();
            }
        }
    }
}

/// Lets each thing be logged once, up to a limit that keeps the log readable.
#[derive(Default)]
pub struct SeenOnce(std::collections::HashSet<String>);

impl SeenOnce {
    pub const MOST: usize = 300;

    pub fn is_full(&self) -> bool {
        self.0.len() >= Self::MOST
    }

    pub fn is_new(&mut self, thing: &str) -> bool {
        !self.is_full() && self.0.insert(thing.to_owned())
    }
}

fn resolve_log_dir() -> PathBuf {
    if let Some(explicit) = std::env::var_os("LARP_SANDBOX_LOG_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(explicit);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(local).join("larp").join("sandbox-logs");
    }
    std::env::temp_dir().join("larp-sandbox-logs")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_thing_is_news_once_and_the_log_cannot_fill_up() {
        let mut seen = SeenOnce::default();
        assert!(seen.is_new("phone"));
        assert!(!seen.is_new("phone"));
        assert!(seen.is_new("box"));
        let logged = (0..10_000).filter(|n| seen.is_new(&n.to_string())).count();
        assert_eq!(logged, SeenOnce::MOST - 2);
    }
}
