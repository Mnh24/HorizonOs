//! The app catalog and its on-disk cache.
//!
//! Finding apps means reading every `.desktop` file and probing many icon
//! paths: hundreds of small reads scattered over the disk. On a hard drive
//! with a cold cache each one can cost a seek, which adds up to seconds. So
//! the result is saved in one small file. The next start reads that single
//! file, shows the apps at once, and only rescans when an application
//! directory has changed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::apps::{self, App};

/// Bump when the cache layout changes, so old caches are ignored.
const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    format: u32,
    /// The application directories as they were when this was scanned.
    stamps: Vec<Stamp>,
    pub apps: Vec<App>,
    /// Icon image files by app id, for the apps that have one.
    pub icons: BTreeMap<String, PathBuf>,
}

/// A directory and when it last changed. Adding, removing or replacing a
/// file changes its directory's modification time, which is what package
/// managers do when apps are installed, removed or updated.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Stamp {
    dir: PathBuf,
    /// Nanoseconds since the Unix epoch, or 0 when the directory is missing.
    modified: i64,
}

fn stamps(data_dirs: &[PathBuf]) -> Vec<Stamp> {
    data_dirs
        .iter()
        .map(|dir| dir.join("applications"))
        .map(|dir| {
            let modified = fs::metadata(&dir)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_nanos() as i64);
            Stamp { dir, modified }
        })
        .collect()
}

impl Catalog {
    /// Reads every app and finds its icon. This is the slow path.
    pub fn scan(data_dirs: &[PathBuf]) -> Self {
        // Stamps are taken first: if a directory changes during the scan, the
        // cache looks stale next time and is rebuilt, never wrongly trusted.
        let stamps = stamps(data_dirs);
        let application_dirs: Vec<PathBuf> = data_dirs.iter().map(|d| d.join("applications")).collect();
        let apps = apps::discover(&application_dirs);
        let icons = apps
            .iter()
            .filter_map(|app| Some((app.id.clone(), apps::find_icon(&app.icon, data_dirs)?)))
            .collect();
        Self {
            format: FORMAT,
            stamps,
            apps,
            icons,
        }
    }

    /// True when no application directory has changed since the scan.
    pub fn is_fresh(&self, data_dirs: &[PathBuf]) -> bool {
        self.format == FORMAT && self.stamps == stamps(data_dirs)
    }

    /// `$XDG_CACHE_HOME/horizon/apps.toml`, falling back to `~/.cache`.
    pub fn default_cache_path() -> Option<PathBuf> {
        Some(
            crate::xdg_dir("XDG_CACHE_HOME", ".cache")?
                .join("horizon")
                .join("apps.toml"),
        )
    }

    /// Loads a cached catalog. Anything unreadable counts as no cache: the
    /// caller scans instead, and the next save replaces the bad file.
    pub fn load(path: &Path) -> Option<Self> {
        let catalog: Self = toml::from_str(&fs::read_to_string(path).ok()?).ok()?;
        (catalog.format == FORMAT).then_some(catalog)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        crate::write_atomic(path, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, thread, time::Duration};

    fn entry(name: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec=x\nIcon=pic\n")
    }

    #[test]
    fn scan_cache_and_detect_changes() {
        let root = env::temp_dir().join(format!("horizon-core-catalog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data = root.join("data");
        let applications = data.join("applications");
        let icons = data.join("icons/hicolor/scalable/apps");
        fs::create_dir_all(&applications).unwrap();
        fs::create_dir_all(&icons).unwrap();
        fs::write(applications.join("one.desktop"), entry("One")).unwrap();
        fs::write(icons.join("pic.svg"), "").unwrap();
        let dirs = [data.clone(), root.join("missing")];

        let catalog = Catalog::scan(&dirs);
        assert_eq!(catalog.apps.len(), 1);
        assert_eq!(catalog.icons["one"], icons.join("pic.svg"));
        assert!(catalog.is_fresh(&dirs));

        // The cache round-trips and is still trusted.
        let cache = root.join("cache/apps.toml");
        catalog.save(&cache).unwrap();
        let loaded = Catalog::load(&cache).unwrap();
        assert_eq!(loaded, catalog);
        assert!(loaded.is_fresh(&dirs));

        // Installing an app makes it stale.
        thread::sleep(Duration::from_millis(20));
        fs::write(applications.join("two.desktop"), entry("Two")).unwrap();
        assert!(!loaded.is_fresh(&dirs));
        assert_eq!(Catalog::scan(&dirs).apps.len(), 2);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bad_or_old_caches_are_ignored() {
        let root = env::temp_dir().join(format!("horizon-core-badcache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let path = root.join("apps.toml");
        assert_eq!(Catalog::load(&path), None);
        fs::write(&path, "not toml [").unwrap();
        assert_eq!(Catalog::load(&path), None);
        fs::write(&path, "format = 0\n").unwrap();
        assert_eq!(Catalog::load(&path), None);
        assert!(!Catalog::default().is_fresh(&[]));
        fs::remove_dir_all(root).unwrap();
    }
}
