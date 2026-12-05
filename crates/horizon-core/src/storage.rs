//! Storage: how full the disk is, and freeing space ("Storage" and
//! "Cleanup recommendations" on Windows).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where space can be freed, in bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Storage {
    pub total: u64,
    pub free: u64,
    /// Files deleted in the file manager (the Recycle Bin).
    pub trash: u64,
    /// Temporary files apps keep (`~/.cache`): safe to delete.
    pub temporary: u64,
    /// Downloaded update and app packages kept after installing them.
    pub packages: u64,
    pub downloads: u64,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn trash_dir() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".local/share")))?;
    Some(data.join("Trash"))
}

fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".cache")))
}

pub const PACKAGE_CACHE: &str = "/var/cache/pacman/pkg";

/// Reads the sizes. Can take some seconds on a hard drive.
pub fn read() -> Storage {
    let (total, free) = disk_space(Path::new("/"));
    let size = |dir: Option<PathBuf>| dir.map_or(0, |d| size_of(&d));
    Storage {
        total,
        free,
        trash: size(trash_dir()),
        temporary: size(cache_dir()),
        packages: size_of(Path::new(PACKAGE_CACHE)),
        downloads: size(home().map(|h| h.join("Downloads"))),
    }
}

/// (total, free) bytes of the disk holding `path`.
fn disk_space(path: &Path) -> (u64, u64) {
    let Ok(output) = Command::new("df")
        .args(["-B1", "--output=size,avail"])
        .arg(path)
        .output()
    else {
        return (0, 0);
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let numbers: Vec<u64> = text
        .lines()
        .nth(1)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();
    match numbers[..] {
        [total, free] => (total, free),
        _ => (0, 0),
    }
}

/// The size of everything under `path`, not following links.
pub fn size_of(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|entry| size_of(&entry.path())).sum()
}

/// Deletes everything in `dir`, keeping `dir` itself. Files in use or not
/// ours are skipped.
fn empty(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let _ = if entry.file_type().is_ok_and(|t| t.is_dir()) {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
    }
}

/// Empties the Recycle Bin.
pub fn empty_trash() -> Result<(), String> {
    let trash = trash_dir().ok_or("no home folder")?;
    for part in ["files", "info", "expunged"] {
        empty(&trash.join(part));
    }
    Ok(())
}

/// Deletes apps' temporary files. Apps make them again when needed.
pub fn clean_temporary() -> Result<(), String> {
    let cache = cache_dir().ok_or("no home folder")?;
    empty(&cache);
    Ok(())
}

/// Deletes kept package downloads and old system logs. Needs the password.
pub fn clean_system(password: &str) -> Result<(), String> {
    crate::settings::run_as_admin(password, &["pacman", "-Scc", "--noconfirm"], "")?;
    crate::settings::run_as_admin(password, &["journalctl", "--vacuum-size=50M"], "").map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_and_empties_a_folder() {
        let dir = std::env::temp_dir().join(format!("horizon-storage-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a"), [0u8; 100]).unwrap();
        fs::write(dir.join("sub/b"), [0u8; 50]).unwrap();
        assert_eq!(size_of(&dir), 150);
        empty(&dir);
        assert_eq!(size_of(&dir), 0);
        assert!(dir.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
