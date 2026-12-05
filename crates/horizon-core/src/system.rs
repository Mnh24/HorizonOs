//! Reads and changes system settings: network, sound, brightness, Bluetooth
//! and battery.
//!
//! Each setting is handled by the standard tool for it (`nmcli` for
//! NetworkManager, `wpctl` for PipeWire, `brightnessctl`, `bluetoothctl`),
//! run with a short time limit. Every function here blocks, so the shell calls
//! them on a background thread. Parsing is kept in separate functions so it
//! can be tested without the tools.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use std::{fs, io};

/// How long a tool may take before it is stopped. `bluetoothctl`, for one,
/// waits forever when the Bluetooth service is not running.
const TIME_LIMIT: Duration = Duration::from_secs(4);
/// Connecting to a Wi-Fi network can take a while.
const CONNECT_TIME_LIMIT: Duration = Duration::from_secs(45);

/// A snapshot of everything quick settings and the taskbar show. `None`
/// means the computer does not have that part, or its service is not running.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// Whether the Wi-Fi radio is on. `None` without Wi-Fi hardware.
    pub wifi: Option<bool>,
    pub link: Link,
    pub volume: Option<Volume>,
    /// Screen brightness in percent. `None` on screens the computer cannot dim.
    pub brightness: Option<f32>,
    /// Whether Bluetooth is on. `None` without a Bluetooth adapter.
    pub bluetooth: Option<bool>,
    pub battery: Option<Battery>,
    /// Whether notification pop-ups are hidden. `None` without mako.
    pub do_not_disturb: Option<bool>,
}

/// How the computer is connected to a network.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Link {
    /// Not known yet, or NetworkManager is not running.
    #[default]
    Unknown,
    Offline,
    Wired,
    Wifi {
        name: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    /// 0.0 to 1.0 (PipeWire allows more, which is shown as 1.0).
    pub level: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub name: String,
    /// Signal strength, 0 to 100.
    pub signal: u8,
    pub security: Security,
    /// The network this computer is connected to.
    pub active: bool,
    /// Connected before, so no password is needed.
    pub saved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Open,
    /// A password (WPA, WPA2, WPA3 or WEP).
    Password,
    /// A company network that needs a user name and certificates (802.1X).
    /// Not supported in quick settings yet.
    Enterprise,
}

/// Reads the whole status. Takes up to a few seconds when services are slow.
pub fn status() -> Status {
    let devices = run(&["nmcli", "-t", "-f", "TYPE,STATE,CONNECTION", "device"]).ok();
    let has_wifi = devices
        .as_deref()
        .is_some_and(|text| parse_devices(text).iter().any(|d| d.kind == "wifi"));
    let wifi = if has_wifi {
        run(&["nmcli", "-t", "radio", "wifi"])
            .ok()
            .map(|text| text.trim() == "enabled")
    } else {
        None
    };
    Status {
        wifi,
        link: devices.as_deref().map_or(Link::Unknown, link_from_devices),
        volume: run(&["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"])
            .ok()
            .and_then(|text| parse_volume(&text)),
        brightness: run(&["brightnessctl", "-m", "-c", "backlight"])
            .ok()
            .and_then(|text| parse_brightness(&text)),
        bluetooth: run(&["bluetoothctl", "show"])
            .ok()
            .and_then(|text| parse_bluetooth_powered(&text)),
        battery: battery(Path::new("/sys/class/power_supply")),
        do_not_disturb: do_not_disturb(),
    }
}

/// The Wi-Fi networks in range, strongest first, one entry per name.
pub fn wifi_networks() -> Vec<WifiNetwork> {
    let Ok(list) = run(&[
        "nmcli",
        "-t",
        "-f",
        "IN-USE,SSID,SIGNAL,SECURITY",
        "device",
        "wifi",
        "list",
    ]) else {
        return Vec::new();
    };
    let saved = run(&["nmcli", "-t", "-f", "NAME,TYPE", "connection", "show"]).unwrap_or_default();
    parse_networks(&list, &parse_saved_wifi(&saved))
}

pub fn set_wifi(on: bool) -> Result<(), String> {
    run(&["nmcli", "radio", "wifi", if on { "on" } else { "off" }]).map(drop)
}

/// Connects to `network`. A saved network reconnects with its stored
/// password; a new one uses `password` and is saved for next time.
/// What [`connect_wifi`] returns when the network did not accept the
/// password. Quick settings shows it under the password field.
pub const WRONG_PASSWORD: &str = "Wrong password. Try again.";

/// Joins `network`. A network that did not accept its password is forgotten
/// again, so the next attempt asks for the password instead of reusing the
/// wrong one.
pub fn connect_wifi(network: &WifiNetwork, password: Option<&str>) -> Result<(), String> {
    let name = network.name.as_str();
    if let Some(password) = password {
        if network.security == Security::Password && password.chars().count() < 8 {
            return Err("Wi-Fi passwords have at least 8 characters.".into());
        }
    }
    let result = if network.saved {
        run_for(&["nmcli", "connection", "up", "id", name], CONNECT_TIME_LIMIT)
    } else if let Some(password) = password.filter(|p| !p.is_empty()) {
        run_for(
            &["nmcli", "device", "wifi", "connect", name, "password", password],
            CONNECT_TIME_LIMIT,
        )
    } else {
        run_for(&["nmcli", "device", "wifi", "connect", name], CONNECT_TIME_LIMIT)
    };
    let Err(problem) = result else {
        return Ok(());
    };
    let wrong_password = is_wrong_password(&problem);
    // nmcli keeps a profile for a new network even when joining fails, and
    // a saved one with a changed password would fail again every time.
    if !network.saved || wrong_password {
        let _ = run(&["nmcli", "connection", "delete", "id", name]);
    }
    if wrong_password {
        Err(WRONG_PASSWORD.into())
    } else {
        Err(problem)
    }
}

fn is_wrong_password(problem: &str) -> bool {
    ["Secrets were required", "802-11-wireless-security", "(7)", "psk"]
        .iter()
        .any(|sign| problem.contains(sign))
}

/// Leaves the network this computer is connected to (it stays saved).
pub fn disconnect_wifi(name: &str) -> Result<(), String> {
    run(&["nmcli", "connection", "down", "id", name]).map(drop)
}

/// Forgets a saved network and its password.
pub fn forget_wifi(name: &str) -> Result<(), String> {
    run(&["nmcli", "connection", "delete", "id", name]).map(drop)
}

/// A Bluetooth device this computer knows: paired before, or found by
/// [`bluetooth_scan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    pub address: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
}

/// Known Bluetooth devices: connected first, then paired, then the others,
/// each group by name. Unnamed devices that are not paired are left out:
/// they are mostly other people's phones and beacons.
pub fn bluetooth_devices() -> Vec<BluetoothDevice> {
    let list = |filter: Option<&str>| {
        let mut command = vec!["bluetoothctl", "devices"];
        command.extend(filter);
        run(&command)
            .map(|text| parse_bluetooth_list(&text))
            .unwrap_or_default()
    };
    let paired: Vec<String> = list(Some("Paired")).into_iter().map(|(a, _)| a).collect();
    let connected: Vec<String> = list(Some("Connected")).into_iter().map(|(a, _)| a).collect();
    merge_bluetooth(list(None), &paired, &connected)
}

fn merge_bluetooth(
    all: Vec<(String, String)>,
    paired: &[String],
    connected: &[String],
) -> Vec<BluetoothDevice> {
    let mut devices: Vec<BluetoothDevice> = all
        .into_iter()
        .map(|(address, name)| BluetoothDevice {
            paired: paired.contains(&address),
            connected: connected.contains(&address),
            address,
            name,
        })
        .filter(|d| d.paired || d.name.replace('-', ":") != d.address)
        .collect();
    devices.sort_by(|a, b| {
        (!a.connected, !a.paired, a.name.to_lowercase()).cmp(&(
            !b.connected,
            !b.paired,
            b.name.to_lowercase(),
        ))
    });
    devices
}

/// Lines such as `Device 00:11:22:33:44:55 Headphones` as (address, name).
fn parse_bluetooth_list(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("Device ")?;
            let (address, name) = rest.split_once(' ').unwrap_or((rest, rest));
            Some((address.to_string(), name.trim().to_string()))
        })
        .collect()
}

/// Looks for nearby devices for about ten seconds; read them afterwards with
/// [`bluetooth_devices`].
pub fn bluetooth_scan() -> Result<(), String> {
    run_for(
        &["bluetoothctl", "--timeout", "10", "scan", "on"],
        Duration::from_secs(15),
    )
    .map(drop)
}

/// Pairs with the device if needed, then connects to it.
pub fn bluetooth_connect(device: &BluetoothDevice) -> Result<(), String> {
    let address = device.address.as_str();
    if !device.paired {
        let text = run_for(
            &["bluetoothctl", "--agent", "NoInputNoOutput", "pair", address],
            Duration::from_secs(30),
        )?;
        if !text.contains("Pairing successful") && !text.contains("AlreadyExists") {
            return Err(format!(
                "Could not pair with {}. Put it in pairing mode and try again.",
                device.name
            ));
        }
        let _ = run(&["bluetoothctl", "trust", address]);
    }
    let text = run_for(&["bluetoothctl", "connect", address], Duration::from_secs(20))?;
    if text.contains("Connection successful") {
        Ok(())
    } else {
        Err(format!(
            "Could not connect to {}. Is it switched on and nearby?",
            device.name
        ))
    }
}

pub fn bluetooth_disconnect(address: &str) -> Result<(), String> {
    run(&["bluetoothctl", "disconnect", address]).map(drop)
}

/// Removes the pairing; the device has to be paired again to be used.
pub fn bluetooth_forget(address: &str) -> Result<(), String> {
    run(&["bluetoothctl", "remove", address]).map(drop)
}

/// A place sound can play: speakers, headphones, a screen over HDMI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundOutput {
    /// PipeWire's id, for [`set_sound_output`].
    pub id: u32,
    pub name: String,
    /// Sound plays here now.
    pub default: bool,
}

pub fn sound_outputs() -> Vec<SoundOutput> {
    run(&["wpctl", "status"])
        .map(|text| parse_devices_list(&text, "Sinks:"))
        .unwrap_or_default()
}

pub fn set_sound_output(id: u32) -> Result<(), String> {
    run(&["wpctl", "set-default", &id.to_string()]).map(drop)
}

/// The "Sinks:" list of the "Audio" part of `wpctl status`, whose lines look
/// like ` │  *   48. Built-in Audio Analog Stereo   [vol: 0.40]`.
fn parse_devices_list(text: &str, list: &str) -> Vec<SoundOutput> {
    let mut outputs = Vec::new();
    let mut in_audio = false;
    let mut in_sinks = false;
    for line in text.lines() {
        let clean = line.trim_start_matches(|c: char| c.is_whitespace() || "│├└─".contains(c));
        if !line.starts_with(|c: char| c.is_whitespace() || "│├└".contains(c)) {
            in_audio = line.trim() == "Audio";
            in_sinks = false;
            continue;
        }
        if line.contains("├─") || line.contains("└─") {
            in_sinks = in_audio && clean.trim() == list;
            continue;
        }
        if !in_sinks {
            continue;
        }
        let (default, rest) = match clean.trim().strip_prefix('*') {
            Some(rest) => (true, rest.trim()),
            None => (false, clean.trim()),
        };
        let Some((id, name)) = rest.split_once(". ") else {
            continue;
        };
        let Ok(id) = id.trim().parse() else {
            continue;
        };
        let name = name.split(" [vol:").next().unwrap_or(name).trim().to_string();
        outputs.push(SoundOutput { id, name, default });
    }
    outputs
}

pub fn set_volume(level: f32) -> Result<(), String> {
    let level = format!("{:.2}", level.clamp(0.0, 1.0));
    run(&["wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", &level]).map(drop)
}

pub fn set_muted(muted: bool) -> Result<(), String> {
    run(&[
        "wpctl",
        "set-mute",
        "@DEFAULT_AUDIO_SINK@",
        if muted { "1" } else { "0" },
    ])
    .map(drop)
}

pub fn set_brightness(percent: f32) -> Result<(), String> {
    // Never all the way to black: a screen at 0 looks like a broken one.
    let percent = format!("{}%", percent.clamp(5.0, 100.0).round());
    run(&["brightnessctl", "-q", "-c", "backlight", "set", &percent]).map(drop)
}

pub fn set_bluetooth(on: bool) -> Result<(), String> {
    let text = run(&["bluetoothctl", "power", if on { "on" } else { "off" }])?;
    if text.contains("succeeded") {
        Ok(())
    } else {
        Err(text
            .lines()
            .last()
            .unwrap_or("Bluetooth did not respond")
            .trim()
            .to_string())
    }
}

/// Runs a tool with the default time limit and returns what it printed.
/// A notification an app showed (through `mako`, the pop-up program).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Notification {
    pub id: u32,
    #[serde(rename = "app_name", default)]
    pub app: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub body: String,
}

/// The mako mode that hides pop-ups. They still go to the list.
const DO_NOT_DISTURB: &str = "do-not-disturb";

/// Whether pop-ups are hidden. `None` when mako is not running.
pub fn do_not_disturb() -> Option<bool> {
    run(&["makoctl", "mode"])
        .ok()
        .map(|text| text.lines().any(|mode| mode.trim() == DO_NOT_DISTURB))
}

pub fn set_do_not_disturb(on: bool) -> Result<(), String> {
    run(&["makoctl", "mode", if on { "-a" } else { "-r" }, DO_NOT_DISTURB]).map(drop)
}

/// The file that lists notifications the user cleared from the list (mako
/// keeps them in its history). It lasts until the computer restarts.
fn cleared_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("horizon-notifications-cleared"))
}

fn cleared() -> Vec<u32> {
    cleared_file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| text.split_whitespace().filter_map(|id| id.parse().ok()).collect())
        .unwrap_or_default()
}

/// Notifications, newest first: those on screen and those that went away,
/// except the ones the user cleared.
pub fn notifications() -> Vec<Notification> {
    let mut all = Vec::new();
    for which in ["list", "history"] {
        if let Ok(text) = run(&["makoctl", which, "-j"]) {
            all.extend(parse_notifications(&text));
        }
    }
    let cleared = cleared();
    all.retain(|n| !cleared.contains(&n.id));
    all.sort_by_key(|n| std::cmp::Reverse(n.id));
    all.dedup_by_key(|n| n.id);
    all
}

fn parse_notifications(json: &str) -> Vec<Notification> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Removes notifications from the list (and from the screen).
pub fn clear_notifications(ids: &[u32]) -> Result<(), String> {
    let path = cleared_file().ok_or("XDG_RUNTIME_DIR is not set")?;
    let mut all = cleared();
    all.extend(ids);
    all.sort_unstable();
    all.dedup();
    let text: Vec<String> = all.iter().map(u32::to_string).collect();
    crate::write_atomic(&path, &text.join("\n")).map_err(|e| e.to_string())?;
    for id in ids {
        let _ = run(&["makoctl", "dismiss", "--no-history", "-n", &id.to_string()]);
    }
    Ok(())
}

/// Microphones and other places sound can be recorded from.
pub fn sound_inputs() -> Vec<SoundOutput> {
    run(&["wpctl", "status"])
        .map(|text| parse_devices_list(&text, "Sources:"))
        .unwrap_or_default()
}

/// The microphone's volume and whether it is muted.
pub fn microphone() -> Option<Volume> {
    run(&["wpctl", "get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .ok()
        .and_then(|text| parse_volume(&text))
}

pub fn set_microphone_volume(level: f32) -> Result<(), String> {
    let level = format!("{:.2}", level.clamp(0.0, 1.0));
    run(&["wpctl", "set-volume", "@DEFAULT_AUDIO_SOURCE@", &level]).map(drop)
}

pub fn set_microphone_muted(muted: bool) -> Result<(), String> {
    run(&[
        "wpctl",
        "set-mute",
        "@DEFAULT_AUDIO_SOURCE@",
        if muted { "1" } else { "0" },
    ])
    .map(drop)
}

/// Airplane mode: whether every radio (Wi-Fi, Bluetooth, mobile) is off.
/// `None` on a computer without radios.
pub fn airplane_mode() -> Option<bool> {
    let entries = fs::read_dir("/sys/class/rfkill").ok()?;
    let mut any = false;
    for entry in entries.flatten() {
        any = true;
        let soft = fs::read_to_string(entry.path().join("soft")).unwrap_or_default();
        if soft.trim() != "1" {
            return Some(false);
        }
    }
    any.then_some(true)
}

pub fn set_airplane_mode(on: bool) -> Result<(), String> {
    run(&["rfkill", if on { "block" } else { "unblock" }, "all"]).map(drop)
}

/// The name of the Wi-Fi hotspot this computer shares, if it is on.
pub fn hotspot() -> Option<String> {
    let text = run(&["nmcli", "-t", "-f", "NAME", "connection", "show", "--active"]).ok()?;
    text.lines().any(|line| line == HOTSPOT).then(|| {
        run(&[
            "nmcli",
            "-g",
            "802-11-wireless.ssid",
            "connection",
            "show",
            HOTSPOT,
        ])
        .map(|ssid| ssid.trim().to_string())
        .unwrap_or_default()
    })
}

const HOTSPOT: &str = "Hotspot";

/// Shares this computer's internet over Wi-Fi ("Mobile hotspot"). The
/// password needs at least 8 characters.
pub fn start_hotspot(name: &str, password: &str) -> Result<(), String> {
    if password.chars().count() < 8 {
        return Err("The password needs at least 8 characters.".into());
    }
    run_for(
        &[
            "nmcli", "device", "wifi", "hotspot", "con-name", HOTSPOT, "ssid", name, "password", password,
        ],
        CONNECT_TIME_LIMIT,
    )
    .map(drop)
}

pub fn stop_hotspot() -> Result<(), String> {
    run(&["nmcli", "connection", "down", HOTSPOT]).map(drop)
}

fn run(command: &[&str]) -> Result<String, String> {
    run_for(command, TIME_LIMIT)
}

fn run_for(command: &[&str], limit: Duration) -> Result<String, String> {
    let (program, args) = command.split_first().ok_or("nothing to run")?;
    let mut child = Command::new(program)
        .args(args)
        // Output in English, whatever the user's language, so it can be read.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|problem| match problem.kind() {
            io::ErrorKind::NotFound => format!("{program} is not installed"),
            _ => format!("could not run {program}: {problem}"),
        })?;

    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} did not answer"));
            }
            Err(problem) => return Err(problem.to_string()),
        }
    };
    let mut out = String::new();
    let mut err = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut out);
    }
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut err);
    }
    if status.success() {
        Ok(out)
    } else {
        let message = if err.trim().is_empty() { out } else { err };
        let message = message.trim().trim_start_matches("Error: ");
        Err(if message.is_empty() {
            format!("{program} failed")
        } else {
            message.to_string()
        })
    }
}

/// Splits one line of `nmcli -t` output into fields. Fields are separated by
/// `:`, and a `:` or `\` inside a field is written as `\:` or `\\`.
fn split_terse(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => fields.last_mut().expect("never empty").extend(chars.next()),
            ':' => fields.push(String::new()),
            c => fields.last_mut().expect("never empty").push(c),
        }
    }
    fields
}

struct Device {
    kind: String,
    state: String,
    connection: String,
}

fn parse_devices(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| {
            let mut fields = split_terse(line).into_iter();
            Some(Device {
                kind: fields.next()?,
                state: fields.next()?,
                connection: fields.next().unwrap_or_default(),
            })
        })
        .collect()
}

fn link_from_devices(text: &str) -> Link {
    let devices = parse_devices(text);
    let connected = |d: &&Device| d.state == "connected";
    if let Some(wifi) = devices.iter().filter(connected).find(|d| d.kind == "wifi") {
        return Link::Wifi {
            name: wifi.connection.clone(),
        };
    }
    if devices.iter().filter(connected).any(|d| d.kind == "ethernet") {
        return Link::Wired;
    }
    Link::Offline
}

fn parse_saved_wifi(text: &str) -> Vec<String> {
    text.lines()
        .map(split_terse)
        .filter(|fields| fields.get(1).is_some_and(|kind| kind == "802-11-wireless"))
        .filter_map(|fields| fields.into_iter().next())
        .collect()
}

fn parse_networks(text: &str, saved: &[String]) -> Vec<WifiNetwork> {
    let mut networks: Vec<WifiNetwork> = Vec::new();
    for line in text.lines() {
        let fields = split_terse(line);
        let [in_use, name, signal, security] = fields.as_slice() else {
            continue;
        };
        // Hidden networks have no name and cannot be picked from a list.
        if name.is_empty() {
            continue;
        }
        let network = WifiNetwork {
            name: name.clone(),
            signal: signal.parse().unwrap_or(0),
            security: if security.contains("802.1X") {
                Security::Enterprise
            } else if security.is_empty() || security == "--" {
                Security::Open
            } else {
                Security::Password
            },
            active: in_use == "*",
            saved: saved.iter().any(|s| s == name),
        };
        // One network often has several access points: keep the best one.
        match networks.iter_mut().find(|n| n.name == network.name) {
            Some(existing) => {
                existing.active |= network.active;
                existing.signal = existing.signal.max(network.signal);
            }
            None => networks.push(network),
        }
    }
    networks.sort_by(|a, b| b.active.cmp(&a.active).then(b.signal.cmp(&a.signal)));
    networks
}

fn parse_volume(text: &str) -> Option<Volume> {
    let rest = text.trim().strip_prefix("Volume:")?.trim();
    let level: f32 = rest.split_whitespace().next()?.parse().ok()?;
    Some(Volume {
        level: level.clamp(0.0, 1.0),
        muted: rest.contains("[MUTED]"),
    })
}

/// `brightnessctl -m` prints `device,class,current,percent%,max`.
fn parse_brightness(text: &str) -> Option<f32> {
    let line = text.lines().next()?;
    let percent = line.split(',').nth(3)?.trim().strip_suffix('%')?;
    percent.parse().ok()
}

fn parse_bluetooth_powered(text: &str) -> Option<bool> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("Powered:"))
        .map(|value| value.trim() == "yes")
}

/// The first laptop battery under `dir` (normally `/sys/class/power_supply`).
/// Batteries of mice and keyboards are left out.
fn battery(dir: &Path) -> Option<Battery> {
    let read = |path: &Path| fs::read_to_string(path).ok().map(|text| text.trim().to_string());
    let mut entries: Vec<_> = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    entries.sort();
    entries.into_iter().find_map(|supply| {
        if read(&supply.join("type"))? != "Battery" {
            return None;
        }
        if read(&supply.join("scope")).is_some_and(|scope| scope == "Device") {
            return None;
        }
        let percent: u8 = read(&supply.join("capacity"))?.parse().ok()?;
        let status = read(&supply.join("status")).unwrap_or_default();
        Some(Battery {
            percent: percent.min(100),
            charging: status == "Charging" || status == "Full",
        })
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_mako_notifications() {
        let json = r#"[{"id": 3, "app_name": "Firefox", "app_icon": null, "summary": "Download finished",
            "body": "report.pdf", "urgency": "normal", "actions": {}}]"#;
        let list = parse_notifications(json);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, 3);
        assert_eq!(list[0].app, "Firefox");
        assert_eq!(list[0].summary, "Download finished");
        assert!(parse_notifications("not json").is_empty());
    }

    #[test]
    fn reads_sound_outputs() {
        let text = "PipeWire 'pipewire-0' [1.2.7]\n \u{2514}\u{2500} Clients:\n        33. WirePlumber\n\nAudio\n \u{251c}\u{2500} Devices:\n \u{2502}      45. Built-in Audio                      [alsa]\n \u{2502}\n \u{251c}\u{2500} Sinks:\n \u{2502}  *   48. Built-in Audio Analog Stereo        [vol: 0.40]\n \u{2502}      52. HDMI / DisplayPort 1 Output         [vol: 1.00 MUTED]\n \u{2502}\n \u{251c}\u{2500} Sources:\n \u{2502}  *   49. Built-in Audio Analog Stereo        [vol: 1.00]\n\nVideo\n \u{251c}\u{2500} Sinks:\n \u{2502}      70. Not audio\n";
        let outputs = parse_devices_list(text, "Sinks:");
        assert_eq!(
            outputs,
            vec![
                SoundOutput {
                    id: 48,
                    name: "Built-in Audio Analog Stereo".into(),
                    default: true
                },
                SoundOutput {
                    id: 52,
                    name: "HDMI / DisplayPort 1 Output".into(),
                    default: false
                },
            ]
        );
    }

    #[test]
    fn bluetooth_lists_sort_and_hide_unnamed_strangers() {
        let all = parse_bluetooth_list(
            "Device AA:AA:AA:AA:AA:01 Zebra Speaker\nDevice AA:AA:AA:AA:AA:02 AA-AA-AA-AA-AA-02\nDevice AA:AA:AA:AA:AA:03 Mouse\nDevice AA:AA:AA:AA:AA:04 Headphones\n",
        );
        let devices = merge_bluetooth(
            all,
            &["AA:AA:AA:AA:AA:03".into(), "AA:AA:AA:AA:AA:04".into()],
            &["AA:AA:AA:AA:AA:04".into()],
        );
        let names: Vec<_> = devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Headphones", "Mouse", "Zebra Speaker"]);
        assert!(devices[0].connected && devices[0].paired);
    }

    #[test]
    fn wrong_passwords_are_recognised() {
        assert!(is_wrong_password(
            "Error: Connection activation failed: (7) Secrets were required, but not provided."
        ));
        assert!(!is_wrong_password("Error: No network with SSID 'x' found."));
    }

    use super::*;

    #[test]
    fn terse_fields_keep_escaped_colons() {
        assert_eq!(
            split_terse(r"*:Cafe\: Free:72:WPA2"),
            ["*", "Cafe: Free", "72", "WPA2"]
        );
        assert_eq!(split_terse(r"a\\b:"), [r"a\b", ""]);
    }

    #[test]
    fn link_prefers_wifi_then_cable() {
        let both = "ethernet:connected:Wired connection 1\nwifi:connected:Home\nloopback:connected (externally):lo\n";
        assert_eq!(link_from_devices(both), Link::Wifi { name: "Home".into() });
        assert_eq!(
            link_from_devices("ethernet:connected:Wired\nwifi:disconnected:\n"),
            Link::Wired
        );
        assert_eq!(
            link_from_devices("ethernet:unavailable:\nwifi:disconnected:\n"),
            Link::Offline
        );
    }

    #[test]
    fn networks_are_merged_sorted_and_classified() {
        let list = "\
:Office:40:WPA2 802.1X
:Cafe:55:
:Home:60:WPA2
*:Home:80:WPA2
::90:WPA2
:Guest:20:--
";
        let saved = parse_saved_wifi("Home:802-11-wireless\nWired connection 1:802-3-ethernet\n");
        assert_eq!(saved, ["Home"]);
        let networks = parse_networks(list, &saved);
        let names: Vec<&str> = networks.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Home", "Cafe", "Office", "Guest"]);
        assert!(networks[0].active && networks[0].saved);
        assert_eq!(networks[0].signal, 80);
        assert_eq!(networks[1].security, Security::Open);
        assert_eq!(networks[2].security, Security::Enterprise);
        assert_eq!(networks[3].security, Security::Open);
        assert!(!networks[1].saved);
    }

    #[test]
    fn volume_brightness_and_bluetooth_output() {
        assert_eq!(
            parse_volume("Volume: 0.40\n"),
            Some(Volume {
                level: 0.4,
                muted: false
            })
        );
        assert_eq!(
            parse_volume("Volume: 1.20 [MUTED]\n"),
            Some(Volume {
                level: 1.0,
                muted: true
            })
        );
        assert_eq!(parse_volume("Invalid object"), None);
        assert_eq!(
            parse_brightness("intel_backlight,backlight,400,40%,1000\n"),
            Some(40.0)
        );
        assert_eq!(parse_brightness(""), None);
        let show = "Controller 00:11:22:33:44:55 (public)\n\tName: pc\n\tPowered: yes\n";
        assert_eq!(parse_bluetooth_powered(show), Some(true));
        assert_eq!(parse_bluetooth_powered("\tPowered: no\n"), Some(false));
        assert_eq!(parse_bluetooth_powered("No default controller available\n"), None);
    }

    #[test]
    fn battery_skips_mice_and_mains() {
        let root = std::env::temp_dir().join(format!("horizon-core-power-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let supply = |name: &str, files: &[(&str, &str)]| {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            for (file, value) in files {
                fs::write(dir.join(file), format!("{value}\n")).unwrap();
            }
        };
        supply("AC", &[("type", "Mains"), ("online", "1")]);
        supply(
            "hidpp_battery_0",
            &[("type", "Battery"), ("scope", "Device"), ("capacity", "90")],
        );
        assert_eq!(battery(&root), None);
        supply(
            "BAT0",
            &[("type", "Battery"), ("capacity", "57"), ("status", "Discharging")],
        );
        assert_eq!(
            battery(&root),
            Some(Battery {
                percent: 57,
                charging: false
            })
        );
        fs::write(root.join("BAT0/status"), "Charging\n").unwrap();
        assert!(battery(&root).unwrap().charging);
        assert_eq!(battery(&root.join("missing")), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tools_that_are_missing_or_slow() {
        assert!(run(&["horizon-no-such-tool"])
            .unwrap_err()
            .contains("not installed"));
        let slow = run_for(&["sleep", "5"], Duration::from_millis(200));
        assert!(slow.unwrap_err().contains("did not answer"));
        assert_eq!(run(&["printf", "hi"]).unwrap(), "hi");
        assert!(run(&["false"]).is_err());
    }
}
