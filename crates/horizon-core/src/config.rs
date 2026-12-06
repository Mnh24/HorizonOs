//! User configuration, stored as TOML in `$XDG_CONFIG_HOME/horizon/config.toml`.
//!
//! Every field has a default, so a missing or partial file is always valid.

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::theme::{Mode, Schedule};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub appearance: Appearance,
    pub taskbar: Taskbar,
    pub welcome: Welcome,
    pub desktop: Desktop,
    pub keyboard: Keyboard,
    pub mouse: Mouse,
    pub power: Power,
    pub clock: Clock,
    pub security: Security,
    pub backup: Backup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Security {
    /// Lock the computer when the screen turns off for not being used, as
    /// Windows asks for the password after the screen went dark.
    pub lock_when_screen_off: bool,
}

impl Default for Security {
    fn default() -> Self {
        Self {
            lock_when_screen_off: true,
        }
    }
}

/// Copying personal folders to a USB drive (Settings > Backup).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    /// The drive's file system label or UUID; `None` before the first backup.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive: Option<String>,
    /// Folders in the home folder to copy, e.g. "Documents".
    pub folders: Vec<String>,
    /// Back up by itself once a day when the drive is plugged in.
    pub automatic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub mode: Mode,
    /// See-through glass panels. Off gives solid panels, which some people
    /// find easier to read.
    #[serde(default = "yes")]
    pub glass: bool,
    #[serde(flatten)]
    pub schedule: Schedule,
    /// A picture for the desktop. `None`: the HorizonOS sky.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wallpaper: Option<PathBuf>,
    /// Text and app size: 1.0 is normal, 1.25 and 1.5 are larger.
    #[serde(default = "normal_size")]
    pub text_size: f32,
    /// The accent colour's id (see `theme::ACCENTS`).
    #[serde(default = "blue")]
    pub accent: String,
    /// Clearer glass and more depth (Settings > Performance). Lightweight
    /// is `glass = false`.
    #[serde(default)]
    pub premium: bool,
}

fn blue() -> String {
    "blue".into()
}

fn normal_size() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            glass: true,
            schedule: Schedule::default(),
            wallpaper: None,
            text_size: 1.0,
            accent: blue(),
            premium: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taskbar {
    /// Desktop entry ids (the file name without `.desktop`), in taskbar order.
    /// The defaults are the file manager, browser and terminal the image ships
    /// until Horizon has its own.
    pub pinned: Vec<String>,
}

impl Default for Taskbar {
    fn default() -> Self {
        Self {
            pinned: ["thunar", "firefox", "foot"].map(String::from).to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Desktop {
    /// Use the classic window manager (labwc) instead of horizon-comp: no
    /// frosted blur, but older X11 apps such as Steam work. Takes effect
    /// the next time the desktop starts.
    pub classic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Welcome {
    /// Open the Welcome window each time the desktop starts.
    pub show_at_startup: bool,
}

impl Default for Welcome {
    fn default() -> Self {
        Self {
            show_at_startup: true,
        }
    }
}

/// Keyboard languages. Alt+Shift or Win+Space switches between them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keyboard {
    /// XKB layouts, first is the default: `"us"`, `"ara"`, or with a
    /// variant, `"iq(ku_ara)"`.
    pub layouts: Vec<String>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            layouts: vec!["us".into()],
        }
    }
}

impl Keyboard {
    /// The XKB layout and variant lists, e.g. `("us,iq", ",ku_ara")`.
    pub fn xkb_names(&self) -> (String, String) {
        let mut layouts = Vec::new();
        let mut variants = Vec::new();
        for entry in self.layouts.iter().filter(|l| !l.trim().is_empty()).take(4) {
            match entry.trim().split_once('(') {
                Some((layout, variant)) => {
                    layouts.push(layout.to_string());
                    variants.push(variant.trim_end_matches(')').to_string());
                }
                None => {
                    layouts.push(entry.trim().to_string());
                    variants.push(String::new());
                }
            }
        }
        if layouts.is_empty() {
            layouts.push("us".into());
            variants.push(String::new());
        }
        (layouts.join(","), variants.join(","))
    }
}

/// Keyboard languages offered in Settings: XKB id, name, taskbar label.
pub const LAYOUTS: &[(&str, &str, &str)] = &[
    ("us", "English (United States)", "ENG"),
    ("gb", "English (United Kingdom)", "ENG"),
    ("ara", "Arabic", "ARA"),
    ("iq(ku_ara)", "Kurdish (Arabic script)", "KUR"),
    ("tr(ku)", "Kurdish (Latin script)", "KUR"),
    ("ir", "Persian", "FA"),
    ("tr", "Turkish", "TR"),
    ("fr", "French", "FR"),
    ("de", "German", "DE"),
    ("es", "Spanish", "ES"),
    ("it", "Italian", "IT"),
    ("pt", "Portuguese", "PT"),
    ("ru", "Russian", "RU"),
    ("ua", "Ukrainian", "UK"),
    ("in(urd-phonetic)", "Urdu", "UR"),
    ("in(hin-wx)", "Hindi", "HI"),
    ("cn", "Chinese", "ZH"),
    ("il", "Hebrew", "HE"),
    ("gr", "Greek", "EL"),
];

/// The name of a keyboard language for people, e.g. "Arabic".
pub fn layout_name(id: &str) -> String {
    LAYOUTS
        .iter()
        .find(|(layout, _, _)| *layout == id)
        .map(|(_, name, _)| name.to_string())
        .unwrap_or_else(|| id.to_string())
}

/// The short label shown in the taskbar, e.g. "ENG".
pub fn layout_label(id: &str) -> String {
    LAYOUTS
        .iter()
        .find(|(layout, _, _)| *layout == id)
        .map(|(_, _, label)| label.to_string())
        .unwrap_or_else(|| id.split('(').next().unwrap_or(id).to_uppercase())
}

/// Switches between keyboard languages, as on Windows.
pub const KEYBOARD_SWITCH_OPTIONS: &str = "grp:alt_shift_toggle,grp:win_space_toggle";

/// Mouse and touchpad.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mouse {
    /// Pointer speed, from -1 (slow) to 1 (fast).
    pub speed: f64,
    /// Touchpad: a tap is a click.
    pub tap_to_click: bool,
    /// Touchpad: the content follows the fingers (as on Windows).
    pub natural_scroll: bool,
    /// Swap the left and right buttons.
    pub left_handed: bool,
}

impl Default for Mouse {
    fn default() -> Self {
        Self {
            speed: 0.0,
            tap_to_click: true,
            natural_scroll: true,
            left_handed: false,
        }
    }
}

/// When the screen turns off and the computer sleeps. 0 means never.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Power {
    pub screen_off_minutes: u32,
    pub sleep_on_battery_minutes: u32,
    pub sleep_plugged_in_minutes: u32,
}

impl Default for Power {
    fn default() -> Self {
        Self {
            screen_off_minutes: 10,
            sleep_on_battery_minutes: 20,
            sleep_plugged_in_minutes: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clock {
    /// 13:45 instead of 1:45 PM.
    pub hours_24: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self { hours_24: true }
    }
}

impl Clock {
    /// The `chrono` format of the time.
    pub fn time_format(&self) -> &'static str {
        if self.hours_24 {
            "%H:%M"
        } else {
            "%-I:%M %p"
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Parse(toml::de::Error),
    Serialize(toml::ser::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "could not access the config file: {e}"),
            Error::Parse(e) => write!(f, "the config file is not valid: {e}"),
            Error::Serialize(e) => write!(f, "could not write the config: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl Config {
    /// `$XDG_CONFIG_HOME/horizon/config.toml`, falling back to `~/.config`.
    pub fn default_path() -> Option<PathBuf> {
        let base = crate::xdg_dir("XDG_CONFIG_HOME", ".config")?;
        Some(base.join("horizon").join("config.toml"))
    }

    /// Loads the config. A file that does not exist yields the defaults.
    pub fn load(path: &Path) -> Result<Self, Error> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(Error::Parse),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Error::Io(e)),
        }
    }

    /// Puts every setting back as after installing, except the keyboard
    /// languages, the welcome window (already seen) and the backup drive,
    /// which the user chose once and would have to find again. The old file
    /// is kept next to it as `config.toml.before-reset`.
    pub fn reset(path: &Path) -> Result<(), Error> {
        let old = Self::load(path).unwrap_or_default();
        if path.exists() {
            fs::copy(path, path.with_extension("toml.before-reset")).map_err(Error::Io)?;
        }
        Self::reset_from(&old).save(path)
    }

    fn reset_from(old: &Self) -> Self {
        Self {
            keyboard: old.keyboard.clone(),
            welcome: old.welcome.clone(),
            backup: old.backup.clone(),
            ..Self::default()
        }
    }

    /// Writes the config. The old file is replaced in one step.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        let text = toml::to_string_pretty(self).map_err(Error::Serialize)?;
        crate::write_atomic(path, &text).map_err(Error::Io)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reset_keeps_keyboard_and_backup() {
        let mut old = Config::default();
        old.appearance.glass = !old.appearance.glass;
        old.backup.drive = Some("MY USB".into());
        old.keyboard = Keyboard {
            layouts: vec!["us".into(), "ara".into()],
        };
        let reset = Config::reset_from(&old);
        assert_eq!(reset.appearance, Config::default().appearance);
        assert_eq!(reset.backup.drive.as_deref(), Some("MY USB"));
        assert_eq!(reset.keyboard, old.keyboard);
    }

    use super::*;
    use std::env;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("horizon-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = temp_dir("missing").join("config.toml");
        assert_eq!(Config::load(&path).unwrap(), Config::default());
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let config: Config = toml::from_str("[appearance]\nmode = \"dark\"\n").unwrap();
        assert_eq!(config.appearance.mode, Mode::Dark);
        assert_eq!(config.appearance.schedule, Schedule::default());
        assert_eq!(config.taskbar, Taskbar::default());
        assert!(config.welcome.show_at_startup);
        assert!(config.appearance.glass);
        assert!(!config.desktop.classic);
        assert_eq!(config.keyboard.layouts, ["us"]);
        assert_eq!(config.power.screen_off_minutes, 10);
    }

    #[test]
    fn keyboard_layouts_become_xkb_names() {
        let keyboard = Keyboard {
            layouts: vec!["us".into(), "iq(ku_ara)".into(), "ara".into()],
        };
        assert_eq!(keyboard.xkb_names(), ("us,iq,ara".into(), ",ku_ara,".into()));
        let empty = Keyboard { layouts: vec![] };
        assert_eq!(empty.xkb_names(), ("us".into(), "".into()));
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("nested").join("config.toml");
        let mut config = Config::default();
        config.appearance.mode = Mode::Light;
        config.taskbar.pinned = vec!["firefox".into()];
        config.appearance.wallpaper = Some("/home/sam/Pictures/beach.jpg".into());
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), config);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_file_is_reported() {
        let dir = temp_dir("invalid");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(&path, "appearance = 3").unwrap();
        assert!(matches!(Config::load(&path), Err(Error::Parse(_))));
        fs::remove_dir_all(dir).unwrap();
    }
}
