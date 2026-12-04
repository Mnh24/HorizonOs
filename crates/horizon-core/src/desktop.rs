//! The desktop: the icons of what is in the Desktop folder, and the
//! pictures that can be the wallpaper.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Folder,
    File,
    /// A `.desktop` file: a shortcut to an app.
    Launcher,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopItem {
    pub path: PathBuf,
    pub name: String,
    pub kind: ItemKind,
    /// For a shortcut: its app's icon name.
    pub icon: Option<String>,
}

/// The Desktop folder: the one the user's folder settings name, else
/// `~/Desktop`.
pub fn desktop_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let configured = fs::read_to_string(home.join(".config/user-dirs.dirs"))
        .ok()
        .and_then(|text| parse_user_dir(&text, "XDG_DESKTOP_DIR", &home));
    Some(configured.unwrap_or_else(|| home.join("Desktop")))
}

fn parse_user_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let line = text.lines().find(|l| l.trim_start().starts_with(key))?;
    let value = line.split_once('=')?.1.trim().trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    };
    // "$HOME/" alone means the desktop is turned off.
    (path != home).then_some(path)
}

/// What is on the desktop: folders first, then files, by name.
pub fn desktop_items(dir: &Path) -> Vec<DesktopItem> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items: Vec<DesktopItem> = entries
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if file_name.starts_with('.') {
                return None;
            }
            let path = entry.path();
            if path.is_dir() {
                return Some(DesktopItem {
                    path,
                    name: file_name,
                    kind: ItemKind::Folder,
                    icon: None,
                });
            }
            if let Some(stem) = file_name.strip_suffix(".desktop") {
                let text = fs::read_to_string(&path).unwrap_or_default();
                let (name, icon) = launcher_name_and_icon(&text);
                return Some(DesktopItem {
                    path,
                    name: name.unwrap_or_else(|| stem.to_string()),
                    kind: ItemKind::Launcher,
                    icon,
                });
            }
            Some(DesktopItem {
                path,
                name: file_name,
                kind: ItemKind::File,
                icon: None,
            })
        })
        .collect();
    items.sort_by_key(|item| {
        let rank = match item.kind {
            ItemKind::Folder => 0,
            ItemKind::Launcher => 1,
            ItemKind::File => 2,
        };
        (rank, item.name.to_lowercase())
    });
    items
}

fn launcher_name_and_icon(text: &str) -> (Option<String>, Option<String>) {
    let mut in_entry = false;
    let (mut name, mut icon) = (None, None);
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
        } else if in_entry {
            if let Some(value) = line.strip_prefix("Name=") {
                name.get_or_insert_with(|| value.to_string());
            } else if let Some(value) = line.strip_prefix("Icon=") {
                icon.get_or_insert_with(|| value.to_string());
            }
        }
    }
    (name, icon)
}

/// Opens an item with its app, as a double-click does.
pub fn open(item: &DesktopItem) -> Result<(), String> {
    let path = item.path.to_string_lossy().to_string();
    let (program, args): (&str, Vec<&str>) = match item.kind {
        ItemKind::Launcher => ("gio", vec!["launch", &path]),
        ItemKind::Folder | ItemKind::File => ("xdg-open", vec![&path]),
    };
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("Could not open {}: {e}", item.name))
}

/// Makes "New folder" (or "New folder 2", ...) in `dir`.
pub fn new_folder(dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for number in 1..1000 {
        let name = if number == 1 {
            "New folder".to_string()
        } else {
            format!("New folder {number}")
        };
        let path = dir.join(name);
        if !path.exists() {
            return fs::create_dir(&path).map(|_| path).map_err(|e| e.to_string());
        }
    }
    Err("too many new folders".into())
}

const PICTURE_TYPES: &[&str] = &["jpg", "jpeg", "png", "webp"];
/// How many pictures the wallpaper list offers; the newest win.
const MAX_PICTURES: usize = 24;

/// Pictures that can be the wallpaper: from Pictures (and its Wallpapers
/// folder) and the system's backgrounds, newest first.
pub fn wallpaper_choices() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/share/backgrounds")];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join("Pictures"));
        dirs.push(home.join("Pictures/Wallpapers"));
    }
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    for dir in dirs {
        collect_pictures(&dir, 2, &mut found);
    }
    // Pictures/Wallpapers is found twice (also inside Pictures).
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found.dedup_by(|a, b| a.1 == b.1);
    found.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    found.into_iter().take(MAX_PICTURES).map(|(_, p)| p).collect()
}

fn collect_pictures(dir: &Path, depth: u32, found: &mut Vec<(SystemTime, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_pictures(&path, depth - 1, found);
            }
            continue;
        }
        let is_picture = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| PICTURE_TYPES.contains(&e.to_lowercase().as_str()));
        if is_picture {
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            found.push((modified, path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_desktop_folder_setting() {
        let home = Path::new("/home/sam");
        let text = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Bureau\"\nXDG_PICTURES_DIR=\"$HOME/Pictures\"\n";
        assert_eq!(
            parse_user_dir(text, "XDG_DESKTOP_DIR", home),
            Some(PathBuf::from("/home/sam/Bureau"))
        );
        assert_eq!(
            parse_user_dir("XDG_DESKTOP_DIR=\"$HOME/\"\n", "XDG_DESKTOP_DIR", home),
            None
        );
    }

    #[test]
    fn lists_folders_first_and_hides_dot_files() {
        let dir = std::env::temp_dir().join(format!("horizon-desktop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Projects")).unwrap();
        fs::write(dir.join("notes.txt"), "hi").unwrap();
        fs::write(dir.join(".hidden"), "").unwrap();
        fs::write(
            dir.join("firefox.desktop"),
            "[Desktop Entry]\nName=Firefox\nIcon=firefox\n",
        )
        .unwrap();
        let items = desktop_items(&dir);
        let names: Vec<_> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Projects", "Firefox", "notes.txt"]);
        assert_eq!(items[1].icon.as_deref(), Some("firefox"));
        let folder = new_folder(&dir).unwrap();
        assert!(folder.ends_with("New folder"));
        assert!(new_folder(&dir).unwrap().ends_with("New folder 2"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
