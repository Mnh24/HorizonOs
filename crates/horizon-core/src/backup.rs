//! Backing up personal folders to a USB drive, and getting them back.
//!
//! This copies *your files* (Documents, Pictures...) into a
//! `HorizonOS Backup/<user>` folder on the drive with rsync. Files deleted
//! on the computer stay in the backup, so a file deleted by mistake can be
//! found there. It is not a copy of the system: HorizonOS itself is put
//! back by installing it again from the USB stick, which keeps nothing but
//! is quick, and the update file can bring an older version back.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Folders offered for backup, in the home folder.
pub const FOLDERS: [&str; 6] = ["Desktop", "Documents", "Pictures", "Music", "Videos", "Downloads"];

/// The folders backed up when the user has not chosen.
pub const DEFAULT_FOLDERS: [&str; 4] = ["Desktop", "Documents", "Pictures", "Videos"];

/// A drive plugged in that a backup can go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    /// Its label, or its UUID when it has no label: how it is recognised
    /// next time.
    pub id: String,
    pub name: String,
    pub mount: PathBuf,
    pub free: u64,
}

impl std::fmt::Display for Drive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({} free)", self.name, crate::human_size(self.free))
    }
}

/// Removable drives that are plugged in and opened (mounted).
pub fn drives() -> Vec<Drive> {
    let Some(text) = run(&["lsblk", "-rbpno", "MOUNTPOINT,HOTPLUG,LABEL,UUID,FSAVAIL,SIZE"]) else {
        return Vec::new();
    };
    text.lines().filter_map(parse_drive).collect()
}

fn parse_drive(line: &str) -> Option<Drive> {
    // -r escapes spaces in values as \x20.
    let fields: Vec<String> = line.split(' ').map(|f| f.replace("\\x20", " ")).collect();
    let [mount, hotplug, label, uuid, free, _size] = fields.as_slice() else {
        return None;
    };
    if mount.is_empty() || hotplug != "1" || !mount.starts_with("/run/media/") {
        return None;
    }
    let id = if label.is_empty() {
        uuid.clone()
    } else {
        label.clone()
    };
    if id.is_empty() {
        return None;
    }
    Some(Drive {
        name: if label.is_empty() {
            "USB drive".into()
        } else {
            label.clone()
        },
        id,
        mount: PathBuf::from(mount),
        free: free.parse().unwrap_or(0),
    })
}

/// Where the backup is on `drive`.
pub fn backup_dir(drive: &Drive) -> PathBuf {
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    drive.mount.join("HorizonOS Backup").join(user)
}

/// When the last backup to `drive` finished, as written in it.
pub fn last_backup(drive: &Drive) -> Option<String> {
    std::fs::read_to_string(backup_dir(drive).join(".last-backup"))
        .ok()
        .map(|s| s.trim().to_string())
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "no home folder".into())
}

/// Copies `folders` to `drive`. `progress` gets a percentage now and then.
pub fn back_up(drive: &Drive, folders: &[String], progress: &dyn Fn(u8)) -> Result<(), String> {
    let home = home()?;
    let target = backup_dir(drive);
    std::fs::create_dir_all(&target).map_err(|e| format!("The drive cannot be written to: {e}"))?;
    let sources: Vec<String> = folders
        .iter()
        .filter(|f| home.join(f).is_dir())
        .map(|f| home.join(f).to_string_lossy().into_owned())
        .collect();
    if sources.is_empty() {
        return Err("None of the chosen folders exist.".into());
    }
    // FAT and exFAT drives (most USB sticks) cannot keep Linux owners and
    // permissions: copy contents and times only.
    let mut args = vec![
        "-rt".to_string(),
        "--modify-window=2".to_string(),
        "--info=progress2".to_string(),
        "--no-inc-recursive".to_string(),
    ];
    args.extend(sources);
    args.push(format!("{}/", target.display()));
    rsync(&args, progress)?;
    let stamp = chrono::Local::now().format("%-d %B %Y, %H:%M").to_string();
    let _ = std::fs::write(target.join(".last-backup"), stamp);
    Ok(())
}

/// Copies everything from the backup back, without replacing files that
/// are newer on the computer.
pub fn restore_all(drive: &Drive, progress: &dyn Fn(u8)) -> Result<(), String> {
    let home = home()?;
    let source = backup_dir(drive);
    if !source.is_dir() {
        return Err("There is no backup on this drive.".into());
    }
    let args = vec![
        "-rt".to_string(),
        "--update".to_string(),
        "--modify-window=2".to_string(),
        "--info=progress2".to_string(),
        "--exclude=.last-backup".to_string(),
        format!("{}/", source.display()),
        format!("{}/", home.display()),
    ];
    rsync(&args, progress)
}

fn rsync(args: &[String], progress: &dyn Fn(u8)) -> Result<(), String> {
    use std::io::Read;
    let mut child = Command::new("rsync")
        .args(args)
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("rsync: {e}"))?;
    let mut out = child.stdout.take().ok_or("rsync: no output")?;
    // Progress lines end with \r, not \n.
    let mut buffer = [0u8; 4096];
    let mut line = String::new();
    while let Ok(n) = out.read(&mut buffer) {
        if n == 0 {
            break;
        }
        for c in String::from_utf8_lossy(&buffer[..n]).chars() {
            if c == '\r' || c == '\n' {
                if let Some(percent) = parse_percent(&line) {
                    progress(percent);
                }
                line.clear();
            } else {
                line.push(c);
            }
        }
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let problem = String::from_utf8_lossy(&output.stderr);
    let last = problem.trim().lines().last().unwrap_or("it stopped").to_string();
    // 23 and 24: some files could not be copied (vanished or unreadable).
    match output.status.code() {
        Some(23 | 24) => Err(format!("Most files were copied, but not all: {last}")),
        _ => Err(format!("The copy stopped: {last}")),
    }
}

/// `   1,234,567  45%   10.00MB/s    0:00:12 (xfr#3, to-chk=0/9)`
fn parse_percent(line: &str) -> Option<u8> {
    line.split_whitespace()
        .find_map(|word| word.strip_suffix('%'))?
        .parse()
        .ok()
}

/// The drive the backup goes to, if it is plugged in.
pub fn find_drive(id: &str) -> Option<Drive> {
    drives().into_iter().find(|d| d.id == id)
}

/// Whether a day has passed since the last backup to `drive`.
pub fn due(drive: &Drive) -> bool {
    let marker = backup_dir(drive).join(".last-backup");
    match std::fs::metadata(marker).and_then(|m| m.modified()) {
        Ok(time) => time.elapsed().is_ok_and(|age| age.as_secs() >= 24 * 3600),
        Err(_) => true,
    }
}

/// True when `path` is inside the backup on some drive (for opening it).
pub fn exists(drive: &Drive) -> bool {
    Path::new(&backup_dir(drive)).is_dir()
}

fn run(args: &[&str]) -> Option<String> {
    let output = Command::new(args[0]).args(&args[1..]).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_usb_drives() {
        let drive =
            parse_drive("/run/media/ali/MY\\x20USB 1 MY\\x20USB 1234-ABCD 8000000000 16000000000").unwrap();
        assert_eq!(drive.id, "MY USB");
        assert_eq!(drive.mount, PathBuf::from("/run/media/ali/MY USB"));
        assert_eq!(drive.free, 8_000_000_000);
        // The computer's own disk is not offered.
        assert!(parse_drive("/ 0  abcd 1000 2000").is_none());
        assert!(parse_drive(" 1   0 0").is_none());
    }

    #[test]
    fn reads_rsync_progress() {
        assert_eq!(
            parse_percent("    1,234,567  45%   10.00MB/s    0:00:12"),
            Some(45)
        );
        assert_eq!(parse_percent("sending incremental file list"), None);
    }
}
