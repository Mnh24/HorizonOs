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

/// Apps that can be let through the firewall, as Windows' "Allow an app
/// through the firewall": their id, name, what they are for, and the
/// nftables rules that let other computers reach them.
pub const FIREWALL_APPS: [(&str, &str, &str, &str); 6] = [
    (
        "sharing",
        "Shared folders (Samba)",
        "Other computers open folders this one shares.",
        "udp dport { 137, 138 } accept\ntcp dport { 139, 445 } accept",
    ),
    (
        "localsend",
        "LocalSend",
        "Receive files from phones and computers nearby.",
        "tcp dport 53317 accept\nudp dport 53317 accept",
    ),
    (
        "phone",
        "KDE Connect and GSConnect",
        "Link your phone: notifications, files and the clipboard.",
        "tcp dport 1714-1764 accept\nudp dport 1714-1764 accept",
    ),
    (
        "steam",
        "Steam (Remote Play, local game copies)",
        "Play from this computer on another screen, copy games between computers.",
        "udp dport 27031-27036 accept\ntcp dport { 27036, 27040 } accept",
    ),
    (
        "remote",
        "Remote desktop (RDP and VNC)",
        "Others see and use this screen when you start a remote desktop app.",
        "tcp dport { 3389, 5900 } accept",
    ),
    (
        "ssh",
        "Remote terminal (SSH)",
        "For experts: log in to this computer from another one.",
        "tcp dport 22 accept",
    ),
];

/// Where the rules of the allowed apps are kept; `firewall.nft` loads it.
pub const FIREWALL_APPS_FILE: &str = "/etc/horizon/firewall-allowed.d/apps.nft";

/// The ids of the apps let through the firewall.
pub fn firewall_apps() -> Vec<String> {
    parse_allowed(&fs::read_to_string(FIREWALL_APPS_FILE).unwrap_or_default())
}

fn parse_allowed(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("# app: "))
        .map(|id| id.trim().to_string())
        .filter(|id| FIREWALL_APPS.iter().any(|(known, ..)| known == id))
        .collect()
}

/// The rules file for `ids`.
fn allowed_rules(ids: &[String]) -> String {
    let mut text =
        String::from("# Apps let through the firewall, written by Settings > Privacy & security.\n");
    for (id, name, _, rules) in FIREWALL_APPS {
        if !ids.iter().any(|chosen| chosen == id) {
            continue;
        }
        text.push_str(&format!("# app: {id}\n# {name}\n"));
        for rule in rules.lines() {
            text.push_str(&format!("add rule inet horizon_firewall input {rule}\n"));
        }
    }
    text
}

/// Lets `ids` through, and reloads the firewall if it is on.
pub fn set_firewall_apps(password: &str, ids: &[String]) -> Result<(), String> {
    let script = format!(
        "mkdir -p /etc/horizon/firewall-allowed.d && cat > {FIREWALL_APPS_FILE} && \
         if systemctl -q is-active {FIREWALL_SERVICE}; then systemctl restart {FIREWALL_SERVICE}; fi"
    );
    crate::settings::run_as_admin(password, &["sh", "-c", &script], &allowed_rules(ids)).map(drop)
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
    fn firewall_apps_round_trip() {
        let ids = vec!["ssh".to_string(), "localsend".to_string()];
        let text = allowed_rules(&ids);
        assert!(text.contains("add rule inet horizon_firewall input tcp dport 22 accept"));
        assert!(text.contains("add rule inet horizon_firewall input udp dport 53317 accept"));
        assert!(!text.contains("3389"));
        // In the list's order, not the order chosen.
        assert_eq!(
            parse_allowed(&text),
            vec!["localsend".to_string(), "ssh".to_string()]
        );
    }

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
