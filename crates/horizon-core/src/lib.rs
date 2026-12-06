//! Shared building blocks for HorizonOS.
//!
//! Nothing in this crate depends on a UI toolkit or a display server, so every
//! component (shell, settings, compositor) can use it and it can be tested
//! anywhere.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

pub mod apps;
pub mod backup;
pub mod catalog;
pub mod clipboard;
pub mod config;
pub mod desktop;
pub mod disks;
pub mod hardware;
pub mod netcheck;
pub mod performance;
pub mod printers;
pub mod search;
pub mod security;
pub mod settings;
pub mod startup;
pub mod storage;
pub mod store;
pub mod system;
pub mod theme;

/// Writes `text` to `path` by writing a temporary file and renaming it, so a
/// crash or power cut can never leave a half-written file behind.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

/// `$<variable>` if set, otherwise `$HOME/<fallback>`.
pub(crate) fn xdg_dir(variable: &str, fallback: &str) -> Option<PathBuf> {
    env::var_os(variable)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
}

/// A size in bytes for people: "14 MB", "1.8 GB".
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} bytes")
    } else if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}
