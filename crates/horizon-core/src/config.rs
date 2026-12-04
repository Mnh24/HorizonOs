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

    /// Writes the config. The old file is replaced in one step.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        let text = toml::to_string_pretty(self).map_err(Error::Serialize)?;
        crate::write_atomic(path, &text).map_err(Error::Io)
    }
}

#[cfg(test)]
mod tests {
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
