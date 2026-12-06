//! The app store's work: finding, installing and removing apps.
//!
//! Apps come from two places: Arch Linux's own packages (installed for the
//! whole computer with pacman, which needs the user's password) and Flathub
//! (installed for the user alone with Flatpak, no password needed). Flathub
//! has apps Arch does not, such as Spotify and Zoom.

use std::fs;
use std::process::Command;

use crate::settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Arch,
    Flathub,
    /// Set up by a HorizonOS helper (Steam and the graphics parts games need).
    Gaming,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Arch => "Arch Linux",
            Source::Flathub => "Flathub",
            Source::Gaming => "HorizonOS",
        }
    }

    /// Whether installing needs the user's password.
    pub fn needs_password(self) -> bool {
        self == Source::Arch
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub source: Source,
    /// The package name (`vlc`) or Flathub id (`com.spotify.Client`).
    pub id: String,
    pub name: String,
    pub summary: String,
    pub installed: bool,
}

/// Popular apps, shown before the user searches: (source, id, name, summary).
const FEATURED: &[(Source, &str, &str, &str)] = &[
    (Source::Arch, "firefox", "Firefox", "Web browser"),
    (
        Source::Arch,
        "chromium",
        "Chromium",
        "Web browser, the open version of Chrome",
    ),
    (
        Source::Arch,
        "libreoffice-fresh",
        "LibreOffice",
        "Documents, spreadsheets and presentations",
    ),
    (Source::Arch, "thunderbird", "Thunderbird", "Email and calendar"),
    (Source::Arch, "vlc", "VLC", "Plays every video and music file"),
    (
        Source::Flathub,
        "com.spotify.Client",
        "Spotify",
        "Music streaming",
    ),
    (Source::Flathub, "us.zoom.Zoom", "Zoom", "Video meetings"),
    (
        Source::Arch,
        "discord",
        "Discord",
        "Chat, voice and video with friends",
    ),
    (Source::Arch, "telegram-desktop", "Telegram", "Messages"),
    (
        Source::Flathub,
        "com.visualstudio.code",
        "Visual Studio Code",
        "Code editor",
    ),
    (Source::Arch, "gimp", "GIMP", "Photo editing"),
    (Source::Arch, "krita", "Krita", "Drawing and painting"),
    (Source::Arch, "inkscape", "Inkscape", "Vector drawing"),
    (
        Source::Arch,
        "obs-studio",
        "OBS Studio",
        "Screen recording and live streaming",
    ),
    (Source::Arch, "kdenlive", "Kdenlive", "Video editing"),
    (
        Source::Arch,
        "audacity",
        "Audacity",
        "Sound recording and editing",
    ),
    (Source::Arch, "blender", "Blender", "3D modelling and animation"),
    (Source::Arch, "qbittorrent", "qBittorrent", "Downloads torrents"),
    (
        Source::Arch,
        "keepassxc",
        "KeePassXC",
        "Keeps your passwords safe",
    ),
    (Source::Arch, "calibre", "Calibre", "E-books"),
    // Small everyday tools, not installed at first so they take no room.
    (
        Source::Arch,
        "gnome-clocks",
        "Clocks",
        "Alarms, timers, stopwatch and world clocks",
    ),
    (
        Source::Arch,
        "gnome-calendar",
        "Calendar",
        "Your appointments, with online calendars",
    ),
    (
        Source::Arch,
        "gnote",
        "Notes",
        "Quick notes that are saved by themselves",
    ),
    (
        Source::Arch,
        "gnome-sound-recorder",
        "Voice Recorder",
        "Record your voice or a meeting",
    ),
    (
        Source::Arch,
        "evince",
        "Document Viewer",
        "PDF files, with search and printing",
    ),
    (
        Source::Arch,
        "xournalpp",
        "Xournal++",
        "Write and draw on PDF files, handwritten notes",
    ),
    (
        Source::Arch,
        "gnome-font-viewer",
        "Fonts",
        "See and install fonts",
    ),
    (
        Source::Flathub,
        "com.belmoussaoui.Decoder",
        "QR Codes",
        "Make and read QR codes",
    ),
    (
        Source::Arch,
        "gnome-characters",
        "Characters",
        "Find and copy special characters",
    ),
    (
        Source::Gaming,
        "steam",
        "Steam",
        "Games, including many Windows games",
    ),
    (
        Source::Flathub,
        "com.usebottles.bottles",
        "Bottles",
        "Run Windows programs, each in its own space",
    ),
];

/// Packages HorizonOS is made of. They cannot be removed here, except the
/// apps in [`REMOVABLE`]: removing the wrong one could stop the computer
/// from starting.
const SYSTEM_LIST: &str = "/usr/share/horizon/system-packages";
const REMOVABLE: &[&str] = &[
    "firefox",
    "libreoffice-fresh",
    "vlc",
    "thunderbird",
    "gimp",
    "steam",
];

pub fn featured() -> Vec<Package> {
    let flatpaks = installed_flatpaks();
    FEATURED
        .iter()
        .map(|&(source, id, name, summary)| Package {
            source,
            id: id.to_string(),
            name: name.to_string(),
            summary: summary.to_string(),
            installed: match source {
                Source::Flathub => flatpaks.iter().any(|f| f == id),
                Source::Arch | Source::Gaming => pacman_has(id),
            },
        })
        .collect()
}

/// Apps matching `query`, from Arch and (when Flatpak is installed) Flathub.
pub fn search(query: &str) -> Vec<Package> {
    let query = query.trim();
    if query.is_empty() {
        return featured();
    }
    let mut found = Vec::new();
    if let Ok(output) = Command::new("pacman")
        .args(["-Ss", query])
        .env("LC_ALL", "C")
        .output()
    {
        found.extend(parse_pacman_search(&String::from_utf8_lossy(&output.stdout)));
    }
    if flatpak_available() {
        let flatpaks = installed_flatpaks();
        let output = Command::new("flatpak")
            .args(["search", "--columns=name,description,application", query])
            .env("LC_ALL", "C")
            .output();
        if let Ok(output) = output {
            let mut apps = parse_flatpak_search(&String::from_utf8_lossy(&output.stdout));
            for app in &mut apps {
                app.installed = flatpaks.contains(&app.id);
            }
            found.extend(apps);
        }
    }
    // Names that match best first: exact, then starting with the query.
    let q = query.to_lowercase();
    found.sort_by_key(|p| {
        let name = p.name.to_lowercase();
        let id = p.id.to_lowercase();
        let rank = if name == q || id == q {
            0
        } else if name.starts_with(&q) || id.starts_with(&q) {
            1
        } else if name.contains(&q) {
            2
        } else {
            3
        };
        (rank, p.source != Source::Arch)
    });
    found.truncate(60);
    found
}

fn parse_pacman_search(text: &str) -> Vec<Package> {
    let mut found: Vec<Package> = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with(' ') {
            continue;
        }
        // "extra/vlc 3.0.21-5 [installed]"
        let Some((repo_and_name, rest)) = line.split_once(' ') else {
            continue;
        };
        let Some((_, name)) = repo_and_name.split_once('/') else {
            continue;
        };
        let summary = lines
            .next_if(|next| next.starts_with(' '))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        found.push(Package {
            source: Source::Arch,
            id: name.to_string(),
            name: name.to_string(),
            summary,
            installed: rest.contains("[installed"),
        });
    }
    found
}

fn parse_flatpak_search(text: &str) -> Vec<Package> {
    text.lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let name = columns.next()?.trim();
            let summary = columns.next().unwrap_or_default().trim();
            let id = columns.next()?.trim();
            (!id.is_empty() && id.contains('.')).then(|| Package {
                source: Source::Flathub,
                id: id.to_string(),
                name: name.to_string(),
                summary: summary.to_string(),
                installed: false,
            })
        })
        .collect()
}

fn pacman_has(name: &str) -> bool {
    Command::new("pacman")
        .args(["-Q", name])
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn flatpak_available() -> bool {
    Command::new("flatpak")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn installed_flatpaks() -> Vec<String> {
    Command::new("flatpak")
        .args(["list", "--app", "--columns=application"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Why `package` cannot be removed, if it cannot.
pub fn protected(package: &Package) -> Option<&'static str> {
    if package.source != Source::Arch || REMOVABLE.contains(&package.id.as_str()) {
        return None;
    }
    let system = fs::read_to_string(SYSTEM_LIST).unwrap_or_default();
    system
        .lines()
        .any(|line| line.trim() == package.id)
        .then_some("Part of HorizonOS")
}

/// Installs `package`. `password` is needed for Arch packages.
pub fn install(package: &Package, password: &str) -> Result<(), String> {
    match package.source {
        Source::Arch => {
            let id = package.id.as_str();
            // An old package list makes the download fail; Arch then needs
            // the whole system updated with it (a partial update can break
            // apps).
            settings::run_as_admin(password, &["pacman", "-S", "--needed", "--noconfirm", id], "")
                .or_else(|_| {
                    settings::run_as_admin(password, &["pacman", "-Syu", "--needed", "--noconfirm", id], "")
                })
                .map(drop)
        }
        Source::Flathub => {
            flatpak(&[
                "remote-add",
                "--user",
                "--if-not-exists",
                "flathub",
                "https://dl.flathub.org/repo/flathub.flatpakrepo",
            ])?;
            flatpak(&[
                "install",
                "--user",
                "--noninteractive",
                "-y",
                "flathub",
                &package.id,
            ])
        }
        Source::Gaming => Command::new("foot")
            .args(["--title", "Set up gaming", "horizon-install-gaming"])
            .spawn()
            .map(drop)
            .map_err(|e| format!("Could not start the gaming set-up: {e}")),
    }
}

pub fn remove(package: &Package, password: &str) -> Result<(), String> {
    if let Some(reason) = protected(package) {
        return Err(format!("{} cannot be removed: {reason}.", package.name));
    }
    match package.source {
        Source::Arch | Source::Gaming => {
            settings::run_as_admin(password, &["pacman", "-Rns", "--noconfirm", &package.id], "").map(drop)
        }
        Source::Flathub => flatpak(&["uninstall", "--user", "--noninteractive", "-y", &package.id]),
    }
}

fn flatpak(args: &[&str]) -> Result<(), String> {
    let output = Command::new("flatpak")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("Flatpak is not installed ({e})"))?;
    if output.status.success() {
        Ok(())
    } else {
        let problem = String::from_utf8_lossy(&output.stderr);
        Err(problem
            .trim()
            .lines()
            .last()
            .unwrap_or("Flatpak failed")
            .to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pacman_search() {
        let text = "extra/vlc 3.0.21-5 [installed]\n    Free and open source multimedia player\nextra/vlc-plugins-all 3.0.21-5\n    All VLC plugins\n";
        let found = parse_pacman_search(text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, "vlc");
        assert!(found[0].installed);
        assert_eq!(found[0].summary, "Free and open source multimedia player");
        assert!(!found[1].installed);
    }

    #[test]
    fn reads_flatpak_search() {
        let text = "Spotify\tOnline music streaming service\tcom.spotify.Client\n";
        let found = parse_flatpak_search(text);
        assert_eq!(found[0].id, "com.spotify.Client");
        assert_eq!(found[0].name, "Spotify");
        assert_eq!(found[0].source, Source::Flathub);
    }

    #[test]
    fn flathub_apps_are_never_protected() {
        let flathub = Package {
            source: Source::Flathub,
            id: "com.spotify.Client".into(),
            name: "Spotify".into(),
            summary: String::new(),
            installed: true,
        };
        assert_eq!(protected(&flathub), None);
    }
}
