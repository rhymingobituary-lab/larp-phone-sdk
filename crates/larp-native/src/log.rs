//! Lightweight per-mod append-only file logger for isolated game diagnostics.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::ui::ModNamespace;

/// Simple line-buffered diagnostic logger that never panics on I/O failure.
pub struct ModLogger {
    namespace: ModNamespace,
    file: Mutex<Option<std::fs::File>>,
    path: PathBuf,
}

impl ModLogger {
    /// Opens `<log_root>/<namespace>.log` (creating parent folders if needed).
    /// Prefers `LARP_SANDBOX_LOG_DIR`, then `%LOCALAPPDATA%/larp/sandbox-logs`, then temp dir.
    pub fn open(namespace: ModNamespace) -> Self {
        let dir = resolve_log_dir();
        let _ = fs::create_dir_all(&dir);
        let path = dir.join(format!("{}.log", namespace.as_str()));
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        Self {
            namespace,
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
                let _ = writeln!(f, "[{}][{}] {}", self.namespace.as_str(), level, msg);
                let _ = f.flush();
            }
        }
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
