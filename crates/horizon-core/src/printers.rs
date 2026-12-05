//! Printers, through CUPS.
//!
//! Most printers made in the last ten years need no setup at all: network
//! printers are found through Avahi, and USB printers through ipp-usb, and
//! CUPS prints to them directly ("driverless"). So this module lists what
//! CUPS can print to, chooses the default one, and prints a test page;
//! anything else is done in the CUPS web page (`http://localhost:631`).

use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    /// The CUPS name, e.g. `HP_LaserJet_M15w`.
    pub name: String,
    /// The name shown to people: the CUPS name with spaces.
    pub title: String,
    pub default: bool,
    /// "Ready", "Printing", "Paused"; empty for one found on the network
    /// that has not printed yet.
    pub state: String,
}

/// The printers CUPS can print to, the default first.
pub fn list() -> Result<Vec<Printer>, String> {
    // -e: also printers found on the network and USB without setup.
    let names = run(&["lpstat", "-e"]).map_err(|_| {
        "The printing service is not running. Restart the computer, then try again.".to_string()
    })?;
    let default = run(&["lpstat", "-d"]).ok().and_then(|text| parse_default(&text));
    let states = run(&["lpstat", "-p"]).unwrap_or_default();
    let mut printers: Vec<Printer> = names
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| Printer {
            name: name.to_string(),
            title: name.replace('_', " "),
            default: default.as_deref() == Some(name),
            state: parse_state(&states, name),
        })
        .collect();
    printers.sort_by_key(|p| !p.default);
    Ok(printers)
}

/// Makes `name` the printer apps choose first (for this user).
pub fn set_default(name: &str) -> Result<(), String> {
    run(&["lpoptions", "-d", name]).map(drop)
}

/// Prints the CUPS test page on `name`.
pub fn print_test_page(name: &str) -> Result<(), String> {
    let page = [
        "/usr/share/cups/data/testprint",
        "/usr/share/cups/data/default-testpage.pdf",
    ]
    .into_iter()
    .find(|path| std::path::Path::new(path).exists())
    .ok_or("the test page is missing")?;
    run(&["lp", "-d", name, "-t", "HorizonOS test page", page]).map(drop)
}

fn run(args: &[&str]) -> Result<String, String> {
    let output = Command::new(args[0])
        .args(&args[1..])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("{}: {e}", args[0]))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let problem = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if problem.is_empty() {
            format!("{} failed", args[0])
        } else {
            problem
        })
    }
}

/// `system default destination: NAME`
fn parse_default(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("system default destination:"))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// From `lpstat -p`: `printer NAME is idle.  enabled since ...`
fn parse_state(text: &str, name: &str) -> String {
    let prefix = format!("printer {name} ");
    let Some(line) = text.lines().find(|line| line.starts_with(&prefix)) else {
        return String::new();
    };
    if line.contains("disabled") {
        "Paused".into()
    } else if line.contains("now printing") {
        "Printing".into()
    } else {
        "Ready".into()
    }
}

/// The power mode (power-profiles-daemon): the current one and the ones
/// this computer has, e.g. `("balanced", ["power-saver", "balanced"])`.
pub fn power_mode() -> Option<(String, Vec<String>)> {
    let current = run(&["powerprofilesctl", "get"]).ok()?.trim().to_string();
    let list = run(&["powerprofilesctl", "list"]).ok()?;
    Some((current, parse_power_modes(&list)))
}

pub fn set_power_mode(mode: &str) -> Result<(), String> {
    run(&["powerprofilesctl", "set", mode]).map(drop)
}

/// The names in `powerprofilesctl list`: lines like `* balanced:`.
fn parse_power_modes(text: &str) -> Vec<String> {
    let mut modes: Vec<String> = text
        .lines()
        // Modes are indented by at most two ("* " marks the current one);
        // their details by four.
        .filter(|line| line.len() - line.trim_start().len() <= 2)
        .filter_map(|line| line.trim().trim_start_matches('*').trim().strip_suffix(':'))
        .map(str::to_string)
        .collect();
    // Least power first, as Windows shows them.
    let rank = |m: &str| match m {
        "power-saver" => 0,
        "balanced" => 1,
        _ => 2,
    };
    modes.sort_by_key(|m| rank(m));
    modes
}

/// The name of a power mode for people.
pub fn power_mode_name(mode: &str) -> &'static str {
    match mode {
        "power-saver" => "Best battery life",
        "balanced" => "Balanced",
        "performance" => "Best performance",
        _ => "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lpstat() {
        assert_eq!(
            parse_default("system default destination: HP_LaserJet\n"),
            Some("HP_LaserJet".into())
        );
        assert_eq!(parse_default("no system default destination\n"), None);
        let states = "printer HP_LaserJet is idle.  enabled since Fri 04 Dec\n\
                      printer Canon now printing Canon-12.  enabled since Fri\n\
                      printer Old disabled since Fri -\n";
        assert_eq!(parse_state(states, "HP_LaserJet"), "Ready");
        assert_eq!(parse_state(states, "Canon"), "Printing");
        assert_eq!(parse_state(states, "Old"), "Paused");
        assert_eq!(parse_state(states, "Epson"), "");
    }

    #[test]
    fn reads_power_modes() {
        let text = "  performance:\n    CpuDriver:\tintel_pstate\n    Degraded:   no\n\n\
                    * balanced:\n    CpuDriver:\tintel_pstate\n    PlatformDriver:\tplaceholder\n\n\
                    \x20 power-saver:\n    CpuDriver:\tintel_pstate\n";
        assert_eq!(
            parse_power_modes(text),
            ["power-saver", "balanced", "performance"]
        );
    }
}
