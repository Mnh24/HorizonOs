//! Reminders shown as notifications while the session runs, as Windows
//! does: a low battery, and a new HorizonOS version. Also runs the daily
//! backup when it is turned on and its drive is plugged in.

use std::fs;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// How often the battery is read.
const BATTERY_EVERY: Duration = Duration::from_secs(60);
/// The first update check, once the desktop has settled and the network is up.
const FIRST_UPDATE_CHECK: Duration = Duration::from_secs(10 * 60);
const UPDATE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// How often to look for the backup drive.
const BACKUP_CHECK_EVERY: Duration = Duration::from_secs(5 * 60);

static BACKING_UP: AtomicBool = AtomicBool::new(false);

/// Starts the reminders on their own thread.
pub fn start() {
    thread::spawn(|| {
        let mut warned_at: Option<u8> = None;
        let mut next_update_check = Instant::now() + FIRST_UPDATE_CHECK;
        let mut announced = String::new();
        let mut next_backup_check = Instant::now() + FIRST_UPDATE_CHECK / 2;
        loop {
            if let Some((percent, discharging)) = battery() {
                warned_at = battery_reminder(percent, discharging, warned_at);
            }
            if Instant::now() >= next_update_check {
                next_update_check = Instant::now() + UPDATE_EVERY;
                if let Some(newest) = newer_version() {
                    if newest != announced {
                        announced = newest.clone();
                        thread::spawn(move || announce_update(&newest));
                    }
                }
            }
            if Instant::now() >= next_backup_check {
                next_backup_check = Instant::now() + BACKUP_CHECK_EVERY;
                automatic_backup();
            }
            thread::sleep(BATTERY_EVERY);
        }
    });
}

/// Backs up once a day when the user turned it on and the drive is in.
fn automatic_backup() {
    let Some(config) = horizon_core::config::Config::default_path()
        .and_then(|path| horizon_core::config::Config::load(&path).ok())
    else {
        return;
    };
    let backup = config.backup;
    let Some(id) = backup.drive.filter(|_| backup.automatic) else {
        return;
    };
    let Some(drive) = horizon_core::backup::find_drive(&id) else {
        return;
    };
    if !horizon_core::backup::due(&drive) || BACKING_UP.swap(true, Ordering::SeqCst) {
        return;
    }
    let folders = if backup.folders.is_empty() {
        horizon_core::backup::DEFAULT_FOLDERS
            .iter()
            .map(|f| f.to_string())
            .collect()
    } else {
        backup.folders
    };
    thread::spawn(move || {
        let result = horizon_core::backup::back_up(&drive, &folders, &|_| {});
        let body = match &result {
            Ok(()) => format!("Your files were copied to {}.", drive.name),
            Err(problem) => problem.clone(),
        };
        let title = if result.is_ok() {
            "Backup done"
        } else {
            "Backup did not finish"
        };
        notify(&["-a", "Backup", "-i", "drive-removable-media", title, &body]);
        BACKING_UP.store(false, Ordering::SeqCst);
    });
}

/// Warns at 10% and again at 5%, once each until the laptop is plugged in.
fn battery_reminder(percent: u8, discharging: bool, warned_at: Option<u8>) -> Option<u8> {
    if !discharging {
        return None;
    }
    let level = match percent {
        0..=5 => 5,
        6..=10 => 10,
        _ => return warned_at,
    };
    if warned_at.is_some_and(|warned| warned <= level) {
        return warned_at;
    }
    let (urgency, body) = if level == 5 {
        (
            "critical",
            format!("{percent}% left. Plug in now: the computer will turn off soon. Save your work."),
        )
    } else {
        ("normal", format!("{percent}% left. Plug in your charger."))
    };
    notify(&[
        "-u",
        urgency,
        "-a",
        "Battery",
        "-i",
        "battery-caution",
        "Battery low",
        &body,
    ]);
    Some(level)
}

/// The battery's charge in percent and whether it is running on it.
fn battery() -> Option<(u8, bool)> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let read = |name: &str| fs::read_to_string(entry.path().join(name)).unwrap_or_default();
        if read("type").trim() != "Battery" {
            continue;
        }
        let percent: u8 = read("capacity").trim().parse().ok()?;
        return Some((percent, read("status").trim() == "Discharging"));
    }
    None
}

/// The newest HorizonOS version, when it is newer than this one.
fn newer_version() -> Option<String> {
    let output = Command::new("horizon-update")
        .arg("--check")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let newest = text
        .lines()
        .find_map(|line| line.strip_prefix("Newest:"))?
        .trim()
        .to_string();
    let installed = fs::read_to_string("/usr/share/horizon/version").unwrap_or_default();
    is_newer(&newest, installed.trim()).then_some(newest)
}

fn is_newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u64>> { v.split('.').map(|n| n.trim().parse().ok()).collect() };
    match (parts(a), parts(b)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// "HorizonOS 0.4.0 is ready"; clicking it opens HorizonOS Update.
fn announce_update(version: &str) {
    let body = format!("HorizonOS {version} is ready to install. Click here to open HorizonOS Update.");
    // --wait: notify-send prints the action when the notification is clicked.
    let clicked = Command::new("notify-send")
        .args([
            "-a",
            "HorizonOS Update",
            "-i",
            "system-software-update",
            "-A",
            "default=Open",
            "--wait",
            "Update available",
            &body,
        ])
        .stderr(Stdio::null())
        .output();
    if clicked.is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "default") {
        let _ = Command::new("horizon-updates").spawn();
    }
}

fn notify(args: &[&str]) {
    let _ = Command::new("notify-send")
        .args(args)
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(!is_newer("0.3.9", "0.3.10"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("unknown", "0.3.0"));
    }

    #[test]
    fn battery_warns_once_per_level() {
        // Plugged in: nothing, and the warnings start again.
        assert_eq!(battery_reminder(4, false, Some(5)), None);
        // Above 10%: nothing new.
        assert_eq!(battery_reminder(50, true, None), None);
        // Already warned at 10%: not again at 9%.
        assert_eq!(battery_reminder(9, true, Some(10)), Some(10));
        // Already warned at 5%: not again.
        assert_eq!(battery_reminder(3, true, Some(5)), Some(5));
    }
}
