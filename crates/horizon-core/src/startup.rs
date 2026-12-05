//! Apps that start by themselves after signing in ("Startup apps" on
//! Windows), kept as standard autostart entries in `~/.config/autostart`.

use std::fs;
use std::path::PathBuf;

use crate::apps::App;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupApp {
    /// The file name without `.desktop`.
    pub id: String,
    pub name: String,
    pub on: bool,
}

fn dir() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("autostart"))
}

/// The user's startup apps, by name.
pub fn list() -> Vec<StartupApp> {
    let Some(dir) = dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut apps: Vec<StartupApp> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let id = path.file_name()?.to_str()?.strip_suffix(".desktop")?.to_string();
            let text = fs::read_to_string(&path).ok()?;
            let (name, on, _) = parse(&text)?;
            Some(StartupApp { id, name, on })
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

/// The commands to run at sign-in, from the startup apps that are on.
pub fn commands() -> Vec<String> {
    let Some(dir) = dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let text = fs::read_to_string(entry.path()).ok()?;
            let (_, on, exec) = parse(&text)?;
            on.then_some(exec)
        })
        .collect()
}

/// (name, on, Exec) of an autostart entry.
fn parse(text: &str) -> Option<(String, bool, String)> {
    let mut in_entry = false;
    let (mut name, mut exec, mut on) = (None, None, true);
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
            "Exec" => exec = Some(value.trim().to_string()),
            "Hidden" if value.trim() == "true" => on = false,
            "X-GNOME-Autostart-enabled" if value.trim() == "false" => on = false,
            _ => {}
        }
    }
    let exec = exec?;
    // Field codes such as %U mean nothing at sign-in.
    let exec = exec
        .split_whitespace()
        .filter(|word| !(word.len() == 2 && word.starts_with('%')))
        .collect::<Vec<_>>()
        .join(" ");
    let name = name.unwrap_or_else(|| exec.split_whitespace().next().unwrap_or_default().to_string());
    Some((name, on, exec))
}

/// Starts `app` at every sign-in.
pub fn add(app: &App) -> Result<(), String> {
    let dir = dir().ok_or("no home folder")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nIcon={}\n",
        app.name, app.exec, app.icon
    );
    crate::write_atomic(&dir.join(format!("{}.desktop", app.id)), &text).map_err(|e| e.to_string())
}

/// Turns a startup app on or off, keeping it in the list.
pub fn set_on(id: &str, on: bool) -> Result<(), String> {
    let path = dir().ok_or("no home folder")?.join(format!("{id}.desktop"));
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| {
            let key = line.split('=').next().unwrap_or_default().trim();
            key != "Hidden" && key != "X-GNOME-Autostart-enabled"
        })
        .map(str::to_string)
        .collect();
    if !on {
        let at = lines
            .iter()
            .position(|line| line.trim() == "[Desktop Entry]")
            .map_or(lines.len(), |i| i + 1);
        lines.insert(at, "Hidden=true".to_string());
    }
    crate::write_atomic(&path, &(lines.join("\n") + "\n")).map_err(|e| e.to_string())
}

/// Removes a startup app from the list.
pub fn remove(id: &str) -> Result<(), String> {
    let path = dir().ok_or("no home folder")?.join(format!("{id}.desktop"));
    fs::remove_file(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_autostart_entries() {
        let (name, on, exec) =
            parse("[Desktop Entry]\nName=Telegram\nExec=telegram-desktop -startintray -- %u\n").unwrap();
        assert_eq!(
            (name.as_str(), on, exec.as_str()),
            ("Telegram", true, "telegram-desktop -startintray --")
        );
        let (_, on, _) = parse("[Desktop Entry]\nName=X\nExec=x\nHidden=true\n").unwrap();
        assert!(!on);
        let (_, on, _) = parse("[Desktop Entry]\nExec=x\nX-GNOME-Autostart-enabled=false\n").unwrap();
        assert!(!on);
        assert!(parse("[Desktop Entry]\nName=No command\n").is_none());
    }
}
