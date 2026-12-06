//! The app catalog: finds installed applications through freedesktop
//! `.desktop` files, searches them and launches them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, io};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    /// The desktop file name without `.desktop`, e.g. `firefox`.
    pub id: String,
    pub name: String,
    /// One-line description, shown under the name.
    pub summary: String,
    /// The `Exec` line, still containing field codes such as `%u`.
    pub exec: String,
    pub icon: String,
    pub keywords: Vec<String>,
}

impl App {
    /// Parses the `[Desktop Entry]` group of a `.desktop` file. Returns `None`
    /// for entries that should not be shown in a launcher.
    pub fn parse(id: &str, text: &str) -> Option<Self> {
        let mut in_entry = false;
        let mut fields: BTreeMap<&str, &str> = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_entry = line == "[Desktop Entry]";
                continue;
            }
            if !in_entry || line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                fields.entry(key.trim()).or_insert(value.trim());
            }
        }

        let get = |key: &str| fields.get(key).copied().unwrap_or_default();
        let hidden = get("NoDisplay") == "true" || get("Hidden") == "true";
        if hidden || get("Type") != "Application" || get("Name").is_empty() {
            return None;
        }
        let exec = get("Exec");
        if exec.is_empty() {
            return None;
        }

        let summary = match get("Comment") {
            "" => get("GenericName"),
            comment => comment,
        };
        Some(Self {
            id: id.to_string(),
            name: get("Name").to_string(),
            summary: summary.to_string(),
            exec: exec.to_string(),
            icon: get("Icon").to_string(),
            keywords: get("Keywords")
                .split(';')
                .filter(|k| !k.is_empty())
                .map(str::to_lowercase)
                .collect(),
        })
    }

    /// The program and arguments to run, with desktop-entry field codes
    /// (`%f`, `%U`, ...) removed and quoting resolved.
    pub fn command(&self) -> Vec<String> {
        let mut args = Vec::new();
        let mut current = String::new();
        let mut in_quotes = false;
        let mut has_token = false;
        let mut chars = self.exec.chars();

        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    in_quotes = !in_quotes;
                    has_token = true;
                }
                '\\' if in_quotes => current.extend(chars.next()),
                // `%%` is a literal percent sign. Any other field code stands
                // for files or metadata that a plain launch does not have, so
                // it expands to nothing.
                '%' => {
                    if chars.next() == Some('%') {
                        current.push('%');
                        has_token = true;
                    }
                }
                c if c.is_whitespace() && !in_quotes => {
                    if has_token || !current.is_empty() {
                        args.push(std::mem::take(&mut current));
                    }
                    has_token = false;
                }
                c => current.push(c),
            }
        }
        if has_token || !current.is_empty() {
            args.push(current);
        }
        args
    }

    /// Starts the app, detached from the caller.
    pub fn launch(&self) -> io::Result<()> {
        let command = self.command();
        let (program, args) = command
            .split_first()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty Exec line"))?;
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop)
    }

    /// How well the app matches a lower-case query. `None` means no match;
    /// lower is better.
    fn rank(&self, query: &str) -> Option<u8> {
        let name = self.name.to_lowercase();
        if name.starts_with(query) {
            Some(0)
        } else if name.split_whitespace().any(|w| w.starts_with(query)) {
            Some(1)
        } else if name.contains(query) {
            Some(2)
        } else if self.keywords.iter().any(|k| k.starts_with(query)) {
            Some(3)
        } else if self.summary.to_lowercase().contains(query) {
            Some(4)
        } else {
            None
        }
    }
}

/// The XDG data directories, most important first.
pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    dirs.extend(crate::xdg_dir("XDG_DATA_HOME", ".local/share"));

    let data_dirs = env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    dirs.extend(data_dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    dirs
}

/// The directories that hold `.desktop` files, most important first.
pub fn application_dirs() -> Vec<PathBuf> {
    data_dirs().into_iter().map(|d| d.join("applications")).collect()
}

/// Finds the image file for a desktop entry's `Icon` value, preferring
/// vector and large images. Only SVG and PNG files are returned.
///
/// This looks in the `hicolor` fallback theme and in `pixmaps`, which is
/// where apps install their own icons. Full icon-theme support (inheritance,
/// symbolic icons) is on the roadmap.
pub fn find_icon(icon: &str, data_dirs: &[PathBuf]) -> Option<PathBuf> {
    const SIZES: [&str; 6] = ["scalable", "256x256", "128x128", "96x96", "64x64", "48x48"];
    const EXTENSIONS: [&str; 2] = ["svg", "png"];

    if icon.is_empty() {
        return None;
    }
    let path = Path::new(icon);
    if path.is_absolute() {
        let supported = path
            .extension()
            .is_some_and(|e| EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)));
        return (supported && path.is_file()).then(|| path.to_path_buf());
    }
    // A name must not be able to point outside of the icon directories.
    if icon.contains('/') {
        return None;
    }

    let themed = data_dirs.iter().flat_map(|dir| {
        SIZES
            .iter()
            .map(move |size| dir.join("icons/hicolor").join(size).join("apps"))
    });
    let pixmaps = data_dirs.iter().map(|dir| dir.join("pixmaps"));
    themed
        .chain(pixmaps)
        .flat_map(|dir| {
            EXTENSIONS
                .iter()
                .map(move |ext| dir.join(format!("{icon}.{ext}")))
        })
        .find(|candidate| candidate.is_file())
}

/// Reads every launchable app from `dirs`, sorted by name. When two
/// directories hold the same id, the earlier directory wins.
pub fn discover(dirs: &[PathBuf]) -> Vec<App> {
    let mut by_id: BTreeMap<String, Option<App>> = BTreeMap::new();
    for dir in dirs {
        for path in desktop_files(dir) {
            let Some(id) = desktop_id(dir, &path) else {
                continue;
            };
            if by_id.contains_key(&id) {
                continue;
            }
            let app = fs::read_to_string(&path)
                .ok()
                .and_then(|text| App::parse(&id, &text));
            // A hidden entry is remembered too, so that it can mask an entry
            // with the same id in a later directory.
            by_id.insert(id, app);
        }
    }
    let mut apps: Vec<App> = by_id.into_values().flatten().collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// The `.desktop` files in `dir` and its subfolders (Windows programs
/// installed with Wine put theirs in `wine/Programs/...`).
fn desktop_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![(dir.to_path_buf(), 0)];
    while let Some((folder, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                if depth < 6 {
                    pending.push((path, depth + 1));
                }
            } else if path.extension().is_some_and(|e| e == "desktop") {
                found.push(path);
            }
        }
    }
    found
}

/// The desktop id: the path inside `dir`, with `/` as `-`.
fn desktop_id(dir: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(dir).ok()?.with_extension("");
    Some(relative.to_str()?.replace('/', "-"))
}

/// Settings pages the Start menu finds by name, as Windows search does:
/// (page word for `horizon-settings`, name, summary, keywords).
const SETTINGS: &[(&str, &str, &str, &str)] = &[
    (
        "wifi",
        "Wi-Fi",
        "Settings: networks, hotspot, airplane mode",
        "wifi wireless internet network hotspot airplane flight vpn ethernet",
    ),
    (
        "bluetooth",
        "Bluetooth",
        "Settings: headphones, speakers, phones",
        "bluetooth headphones earbuds speaker pair devices",
    ),
    (
        "mouse",
        "Mouse & touchpad",
        "Settings: pointer speed, tap to click",
        "mouse touchpad trackpad pointer cursor scroll click left-handed",
    ),
    (
        "printers",
        "Printers",
        "Settings: printers and test page",
        "printer printers print printing scanner",
    ),
    (
        "sound",
        "Sound",
        "Settings: volume, speakers, microphone",
        "sound volume speaker speakers microphone mic headphones audio mute",
    ),
    (
        "display",
        "Display brightness",
        "Settings: screen brightness",
        "display screen brightness monitor",
    ),
    (
        "power",
        "Power & sleep",
        "Settings: battery, sleep, screen off",
        "power battery sleep screen off energy saver performance",
    ),
    (
        "personalisation",
        "Wallpaper & colours",
        "Settings: background, dark mode",
        "wallpaper background theme dark light mode colour color personalize personalise",
    ),
    (
        "apps",
        "Default apps & startup",
        "Settings: which app opens files, apps at sign-in",
        "default apps open with startup autostart browser",
    ),
    (
        "accounts",
        "Your account & password",
        "Settings: password, sign-in",
        "account accounts user users password sign login",
    ),
    (
        "time",
        "Date, time & clock",
        "Settings: time zone, 12- or 24-hour clock",
        "date time clock zone timezone hour",
    ),
    (
        "keyboard",
        "Keyboard languages",
        "Settings: Arabic and other keyboards",
        "keyboard language languages arabic input typing layout kurdish",
    ),
    (
        "storage",
        "Storage",
        "Settings: free space, clean up files",
        "storage disk space free clean cleanup recycle trash temporary",
    ),
    (
        "accessibility",
        "Text size",
        "Settings: make text and apps bigger",
        "accessibility text size bigger larger font zoom scale",
    ),
    (
        "update",
        "HorizonOS Update",
        "Settings: check for updates",
        "update updates upgrade new version",
    ),
    (
        "about",
        "About this PC",
        "Settings: computer name, memory, version",
        "about computer pc name rename version memory ram processor specs system info",
    ),
];

/// The Settings pages, as Start menu entries (id `settings:PAGE`).
pub fn settings_shortcuts() -> Vec<App> {
    SETTINGS
        .iter()
        .map(|(word, name, summary, keywords)| App {
            id: format!("settings:{word}"),
            name: name.to_string(),
            summary: summary.to_string(),
            exec: format!("horizon-settings {word}"),
            icon: "preferences-system".into(),
            keywords: keywords.split_whitespace().map(String::from).collect(),
        })
        .collect()
}

/// Apps matching `query`, best match first. An empty query returns everything.
pub fn search<'a>(apps: &'a [App], query: &str) -> Vec<&'a App> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return apps.iter().collect();
    }
    let mut hits: Vec<(u8, &App)> = apps
        .iter()
        .filter_map(|app| Some((app.rank(&query)?, app)))
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, app)| app).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_settings() {
        let shortcuts = settings_shortcuts();
        let found = search(&shortcuts, "wifi");
        assert_eq!(found[0].exec, "horizon-settings wifi");
        assert_eq!(search(&shortcuts, "arabic")[0].name, "Keyboard languages");
        assert!(search(&shortcuts, "firefox").is_empty());
    }

    const FIREFOX: &str = "\
[Desktop Entry]
Type=Application
Name=Firefox
GenericName=Web Browser
Exec=/usr/lib/firefox/firefox %u
Icon=firefox
Keywords=Internet;WWW;Browser;

[Desktop Action new-window]
Name=New Window
Exec=/usr/lib/firefox/firefox --new-window
";

    fn app(name: &str, summary: &str, exec: &str) -> App {
        App {
            id: name.to_lowercase(),
            name: name.to_string(),
            summary: summary.to_string(),
            exec: exec.to_string(),
            icon: String::new(),
            keywords: Vec::new(),
        }
    }

    #[test]
    fn parses_the_main_group_only() {
        let app = App::parse("firefox", FIREFOX).unwrap();
        assert_eq!(app.name, "Firefox");
        assert_eq!(app.summary, "Web Browser");
        assert_eq!(app.keywords, ["internet", "www", "browser"]);
        assert_eq!(app.command(), ["/usr/lib/firefox/firefox"]);
    }

    #[test]
    fn skips_entries_that_are_not_launchable() {
        let hidden = "[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n";
        let link = "[Desktop Entry]\nType=Link\nName=X\nURL=https://example.org\n";
        let no_exec = "[Desktop Entry]\nType=Application\nName=X\n";
        assert_eq!(App::parse("x", hidden), None);
        assert_eq!(App::parse("x", link), None);
        assert_eq!(App::parse("x", no_exec), None);
    }

    #[test]
    fn command_handles_quotes_and_field_codes() {
        let a = app("A", "", r#"sh -c "echo \"hi there\" 100%%" %F --flag "" "#);
        assert_eq!(a.command(), ["sh", "-c", r#"echo "hi there" 100%"#, "--flag", ""]);
    }

    #[test]
    fn search_ranks_name_prefix_first() {
        let apps = [
            app("Text Editor", "Edit files", "edit"),
            app("Files", "Browse folders", "files"),
            app("Profiles", "Manage users", "profiles"),
        ];
        let names = |q: &str| -> Vec<&str> { search(&apps, q).iter().map(|a| a.name.as_str()).collect() };
        assert_eq!(names("fil"), ["Files", "Profiles", "Text Editor"]);
        assert_eq!(names("  EDIT "), ["Text Editor"]);
        assert_eq!(names("zzz"), Vec::<&str>::new());
        assert_eq!(names("").len(), 3);
    }

    #[test]
    fn discover_prefers_earlier_directories() {
        let root = env::temp_dir().join(format!("horizon-core-apps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (user, system) = (root.join("user"), root.join("system"));
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&system).unwrap();

        let entry = |name: &str| format!("[Desktop Entry]\nType=Application\nName={name}\nExec=x\n");
        fs::write(system.join("a.desktop"), entry("System A")).unwrap();
        fs::write(user.join("a.desktop"), entry("User A")).unwrap();
        fs::write(system.join("b.desktop"), entry("B")).unwrap();
        // Hidden by the user: must mask the system entry.
        fs::write(user.join("b.desktop"), entry("B") + "Hidden=true\n").unwrap();
        fs::write(system.join("notes.txt"), "not a desktop file").unwrap();
        // Windows programs: Wine puts their entries in subfolders.
        let wine = user.join("wine/Programs/Paint");
        fs::create_dir_all(&wine).unwrap();
        fs::write(wine.join("Paint.desktop"), entry("Paint")).unwrap();

        let apps = discover(&[user, system, root.join("does-not-exist")]);
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Paint", "User A"]);
        assert_eq!(apps[0].id, "wine-Programs-Paint-Paint");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn find_icon_prefers_vector_then_size() {
        let root = env::temp_dir().join(format!("horizon-core-icons-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let touch = |relative: &str| {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            path
        };
        let small = touch("icons/hicolor/48x48/apps/editor.png");
        let dirs = [root.clone()];
        assert_eq!(find_icon("editor", &dirs), Some(small));
        let large = touch("icons/hicolor/256x256/apps/editor.png");
        assert_eq!(find_icon("editor", &dirs), Some(large));
        let vector = touch("icons/hicolor/scalable/apps/editor.svg");
        assert_eq!(find_icon("editor", &dirs), Some(vector.clone()));

        let pixmap = touch("pixmaps/legacy.png");
        assert_eq!(find_icon("legacy", &dirs), Some(pixmap));
        let unsupported = touch("pixmaps/old.xpm");
        assert_eq!(find_icon(unsupported.to_str().unwrap(), &dirs), None);
        assert_eq!(find_icon(vector.to_str().unwrap(), &dirs), Some(vector));

        assert_eq!(find_icon("missing", &dirs), None);
        assert_eq!(find_icon("", &dirs), None);
        assert_eq!(find_icon("../pixmaps/legacy", &dirs), None);
        fs::remove_dir_all(root).unwrap();
    }
}
