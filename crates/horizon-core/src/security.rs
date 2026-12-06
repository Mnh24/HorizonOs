//! Privacy & security: the firewall, disk encryption, and what updates were
//! installed.
//!
//! The firewall is the kernel's own (nftables), with HorizonOS's rules in
//! `/etc/horizon/firewall.nft`: everything this computer asks for is let
//! back in, and other computers can only reach what it needs to find
//! printers and share a hotspot. `horizon-firewall.service` loads them.

use std::fs;
use std::process::Command;

const FIREWALL_SERVICE: &str = "horizon-firewall.service";

/// `Some(true)` when the firewall is on; `None` when it is not installed.
pub fn firewall_on() -> Option<bool> {
    let output = Command::new("systemctl")
        .args(["is-active", FIREWALL_SERVICE])
        .output()
        .ok()?;
    let state = String::from_utf8_lossy(&output.stdout).trim().to_string();
    match state.as_str() {
        "active" => Some(true),
        "inactive" | "failed" => Some(false),
        _ => std::path::Path::new("/etc/horizon/firewall.nft")
            .exists()
            .then_some(false),
    }
}

pub fn set_firewall(password: &str, on: bool) -> Result<(), String> {
    let action = if on { "enable" } else { "disable" };
    crate::settings::run_as_admin(password, &["systemctl", action, "--now", FIREWALL_SERVICE], "").map(drop)
}

/// Whether the disk HorizonOS runs from is encrypted (LUKS).
pub fn disk_encrypted() -> Option<bool> {
    let source = run(&["findmnt", "-no", "SOURCE", "/"])?;
    let source = source.trim().split('[').next()?.to_string();
    // -s: the device and everything it sits on.
    let types = run(&["lsblk", "-snro", "TYPE,FSTYPE", &source])?;
    Some(
        types
            .lines()
            .any(|l| l.contains("crypt") || l.contains("crypto_LUKS")),
    )
}

/// One installed or updated package, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateRecord {
    pub date: String,
    pub what: String,
}

/// The last `limit` installs and updates, from the package manager's log.
pub fn update_history(limit: usize) -> Vec<UpdateRecord> {
    let text = fs::read_to_string("/var/log/pacman.log").unwrap_or_default();
    parse_pacman_log(&text, limit)
}

/// Lines like `[2026-12-05T10:31:02+0300] [ALPM] upgraded firefox (1 -> 2)`.
fn parse_pacman_log(text: &str, limit: usize) -> Vec<UpdateRecord> {
    let mut records: Vec<UpdateRecord> = text
        .lines()
        .rev()
        .filter_map(|line| {
            let (stamp, rest) = line.strip_prefix('[')?.split_once("] [ALPM] ")?;
            let what = if let Some(rest) = rest.strip_prefix("upgraded ") {
                let (name, versions) = rest.split_once(" (")?;
                let new = versions.trim_end_matches(')').rsplit(" -> ").next()?;
                format!("{name} updated to {new}")
            } else if let Some(rest) = rest.strip_prefix("installed ") {
                let (name, version) = rest.split_once(" (")?;
                format!("{name} {} installed", version.trim_end_matches(')'))
            } else {
                let rest = rest.strip_prefix("removed ")?;
                format!("{} removed", rest.split(" (").next()?)
            };
            Some(UpdateRecord {
                date: stamp.get(..10).unwrap_or(stamp).to_string(),
                what,
            })
        })
        .collect();
    records.truncate(limit);
    records
}

fn run(args: &[&str]) -> Option<String> {
    let output = Command::new(args[0])
        .args(&args[1..])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pacman_log() {
        let log = "[2026-12-01T10:00:00+0300] [ALPM] installed vlc (3.0.21-1)\n\
                   [2026-12-01T10:00:01+0300] [PACMAN] Running 'pacman -Syu'\n\
                   [2026-12-05T10:31:02+0300] [ALPM] upgraded firefox (133.0-1 -> 134.0-1)\n\
                   [2026-12-05T10:32:00+0300] [ALPM] removed oldapp (1.0-1)\n";
        let records = parse_pacman_log(log, 2);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].what, "oldapp removed");
        assert_eq!(records[1].what, "firefox updated to 134.0-1");
        assert_eq!(records[1].date, "2026-12-05");
    }
}
