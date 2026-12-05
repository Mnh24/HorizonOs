//! What the Settings app reads and changes beyond quick settings: facts about
//! the computer, default apps, the time zone and the user's password.
//!
//! Changes to the whole computer (time zone, password) run through `sudo`
//! with the password the user types in the Settings window.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs};

/// Facts for the About page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    pub device_name: String,
    pub processor: String,
    /// Memory, in bytes.
    pub memory: u64,
    /// The system disk's size and free space, in bytes.
    pub disk_total: u64,
    pub disk_free: u64,
    pub linux: String,
    pub horizon: String,
}

pub fn about() -> About {
    let read = |path: &str| fs::read_to_string(path).unwrap_or_default();
    let (disk_total, disk_free) = disk_space("/");
    About {
        device_name: read("/etc/hostname").trim().to_string(),
        processor: parse_processor(&read("/proc/cpuinfo")),
        memory: parse_memory(&read("/proc/meminfo")),
        disk_total,
        disk_free,
        linux: read("/proc/sys/kernel/osrelease").trim().to_string(),
        horizon: horizon_version(),
    }
}

/// The installed HorizonOS version (0.1.0 did not record it).
pub fn horizon_version() -> String {
    fs::read_to_string("/usr/share/horizon/version")
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| "0.1.0".to_string())
}

fn parse_processor(cpuinfo: &str) -> String {
    let name = cpuinfo
        .lines()
        .find_map(|line| {
            line.strip_prefix("model name")?
                .split_once(':')
                .map(|(_, v)| v.trim())
        })
        .unwrap_or("Unknown")
        .to_string();
    let cores = cpuinfo.lines().filter(|l| l.starts_with("processor")).count();
    if cores > 1 {
        format!("{name} ({cores} threads)")
    } else {
        name
    }
}

fn parse_memory(meminfo: &str) -> u64 {
    meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
        .map_or(0, |kib| kib * 1024)
}

fn disk_space(path: &str) -> (u64, u64) {
    let Ok(output) = Command::new("df")
        .args(["-B1", "--output=size,avail", path])
        .output()
    else {
        return (0, 0);
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut numbers = text
        .lines()
        .nth(1)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|n| n.parse().ok());
    (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0))
}

/// A kind of file or link with an app that opens it by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultKind {
    pub label: &'static str,
    /// The types it covers; the first decides what is shown as the default.
    pub mime_types: &'static [&'static str],
}

pub const DEFAULT_KINDS: &[DefaultKind] = &[
    DefaultKind {
        label: "Web browser",
        mime_types: &["x-scheme-handler/https", "x-scheme-handler/http", "text/html"],
    },
    DefaultKind {
        label: "Files",
        mime_types: &["inode/directory"],
    },
    DefaultKind {
        label: "Email",
        mime_types: &["x-scheme-handler/mailto"],
    },
    DefaultKind {
        label: "Pictures",
        mime_types: &["image/jpeg", "image/png", "image/gif", "image/webp"],
    },
    DefaultKind {
        label: "Music",
        mime_types: &["audio/mpeg", "audio/flac", "audio/ogg", "audio/x-wav"],
    },
    DefaultKind {
        label: "Videos",
        mime_types: &["video/mp4", "video/x-matroska", "video/webm", "video/x-msvideo"],
    },
    DefaultKind {
        label: "PDF documents",
        mime_types: &["application/pdf"],
    },
    DefaultKind {
        label: "Text files",
        mime_types: &["text/plain"],
    },
];

/// An app that can be the default for a kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The desktop file name, such as `firefox.desktop`.
    pub id: String,
    pub name: String,
}

/// For each of [`DEFAULT_KINDS`]: the apps that can open it and the
/// current default (an index into the apps).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultApps {
    pub kind: DefaultKind,
    pub choices: Vec<Choice>,
    pub current: Option<usize>,
}

pub fn default_apps() -> Vec<DefaultApps> {
    let apps = installed_desktop_files();
    DEFAULT_KINDS
        .iter()
        .map(|kind| {
            let main = kind.mime_types[0];
            let choices: Vec<Choice> = apps
                .iter()
                .filter(|app| app.mime_types.iter().any(|m| m == main))
                .map(|app| Choice {
                    id: app.id.clone(),
                    name: app.name.clone(),
                })
                .collect();
            let current = query_default(main).and_then(|id| choices.iter().position(|c| c.id == id));
            DefaultApps {
                kind: *kind,
                choices,
                current,
            }
        })
        .collect()
}

/// Makes `app_id` open every type of `kind`.
pub fn set_default_app(kind: &DefaultKind, app_id: &str) -> Result<(), String> {
    let mut args = vec!["default", app_id];
    args.extend(kind.mime_types);
    let output = Command::new("xdg-mime")
        .args(&args)
        .output()
        .map_err(|e| format!("could not run xdg-mime: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn query_default(mime: &str) -> Option<String> {
    let output = Command::new("xdg-mime")
        .args(["query", "default", mime])
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!id.is_empty()).then_some(id)
}

struct DesktopFile {
    id: String,
    name: String,
    mime_types: Vec<String>,
}

/// Apps from the system and the user's own folder; the user's win.
fn installed_desktop_files() -> Vec<DesktopFile> {
    let mut dirs = vec![PathBuf::from("/usr/share/applications")];
    if let Some(home) = env::var_os("HOME") {
        dirs.push(Path::new(&home).join(".local/share/applications"));
    }
    let mut found = BTreeMap::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().to_string();
            if !id.ends_with(".desktop") {
                continue;
            }
            match fs::read_to_string(entry.path())
                .ok()
                .and_then(|t| parse_desktop_file(&t))
            {
                Some((name, mime_types)) => {
                    found.insert(id.clone(), DesktopFile { id, name, mime_types });
                }
                None => {
                    found.remove(&id);
                }
            }
        }
    }
    let mut apps: Vec<_> = found.into_values().collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// The name and types of an app's desktop file; `None` for hidden ones.
fn parse_desktop_file(text: &str) -> Option<(String, Vec<String>)> {
    let mut in_entry = false;
    let (mut name, mut mime_types) = (None, Vec::new());
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Name" => name = Some(value.trim().to_string()),
            "MimeType" => {
                mime_types = value
                    .split(';')
                    .filter(|m| !m.is_empty())
                    .map(String::from)
                    .collect();
            }
            "NoDisplay" | "Hidden" if value.trim() == "true" => return None,
            _ => {}
        }
    }
    Some((name?, mime_types))
}

/// Runs `command` as the administrator, with `password` (the user's own).
/// Returns what it printed, or why it failed; a wrong password says so.
///
/// The password is checked on its own first: a wrong one then costs one
/// try (three in a row lock the account for a few minutes), and the input
/// meant for the command can never be taken for a password.
pub fn run_as_admin(password: &str, command: &[&str], input: &str) -> Result<String, String> {
    let check = sudo(&["-S", "-k", "-p", "", "-v"], &format!("{password}\n"))?;
    if !check.status.success() {
        return Err(WRONG_PASSWORD.to_string());
    }
    // -n: use the permission just given, never read a password from `input`.
    let mut args = vec!["-n"];
    args.extend(command);
    let output = sudo(&args, input)?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).to_string());
    }
    let problem = String::from_utf8_lossy(&output.stderr);
    Err(problem
        .trim()
        .lines()
        .last()
        .unwrap_or("it did not work")
        .to_string())
}

fn sudo(args: &[&str], input: &str) -> Result<std::process::Output, String> {
    let mut child = Command::new("sudo")
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run sudo: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    child.wait_with_output().map_err(|e| e.to_string())
}

/// What [`run_as_admin`] returns for a wrong password.
pub const WRONG_PASSWORD: &str =
    "That password is not right. After 3 wrong tries, wait 10 minutes before trying again.";

/// The signed-in user's name.
pub fn user_name() -> String {
    env::var("USER").unwrap_or_else(|_| "user".to_string())
}

/// Changes the user's password: `current` proves it is them.
pub fn change_password(current: &str, new: &str) -> Result<(), String> {
    if new.chars().count() < 4 {
        return Err("Use at least 4 characters.".into());
    }
    if new.contains(['\n', ':']) {
        return Err("The password cannot contain : or a line break.".into());
    }
    let line = format!("{}:{new}\n", user_name());
    run_as_admin(current, &["chpasswd"], &line).map(drop)
}

/// The time zone, such as `Europe/London`, and whether the clock is set
/// from the internet.
pub fn time_settings() -> (String, bool) {
    let show = |property: &str| {
        Command::new("timedatectl")
            .args(["show", "-p", property, "--value"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    (show("Timezone"), show("NTP") == "yes")
}

pub fn time_zones() -> Vec<String> {
    Command::new("timedatectl")
        .arg("list-timezones")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

pub fn set_time_zone(password: &str, zone: &str) -> Result<(), String> {
    run_as_admin(password, &["timedatectl", "set-timezone", zone], "").map(drop)
}

pub fn set_automatic_time(password: &str, on: bool) -> Result<(), String> {
    let value = if on { "true" } else { "false" };
    run_as_admin(password, &["timedatectl", "set-ntp", value], "").map(drop)
}

/// Renames this computer, as other computers and phones on the network see it.
pub fn set_device_name(password: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    let fits = !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !fits {
        return Err("Use only letters A to Z, numbers and dashes (-), with no spaces.".into());
    }
    run_as_admin(password, &["hostnamectl", "set-hostname", name], "").map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_processor_and_memory() {
        let cpu = "processor\t: 0\nmodel name\t: Intel(R) Core(TM) i3\nprocessor\t: 1\nmodel name\t: Intel(R) Core(TM) i3\n";
        assert_eq!(parse_processor(cpu), "Intel(R) Core(TM) i3 (2 threads)");
        assert_eq!(
            parse_memory("MemTotal:        2048000 kB\nMemFree: 1 kB\n"),
            2048000 * 1024
        );
    }

    #[test]
    fn reads_desktop_files() {
        let firefox = "[Desktop Entry]\nName=Firefox\nMimeType=text/html;x-scheme-handler/https;\n[Desktop Action new]\nName=New Window\n";
        let (name, types) = parse_desktop_file(firefox).unwrap();
        assert_eq!(name, "Firefox");
        assert_eq!(types, ["text/html", "x-scheme-handler/https"]);
        assert!(parse_desktop_file("[Desktop Entry]\nName=Hidden\nNoDisplay=true\n").is_none());
    }
}
