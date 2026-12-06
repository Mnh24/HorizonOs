//! HorizonOS Settings: one window for the computer's settings, laid out like
//! Settings on Windows: pages on the left, their settings on the right.
//!
//! Quick settings (the Wi-Fi and sound icons on the taskbar) cover the
//! everyday switches; this app has everything, including what needs more
//! room: default apps, the password, the time zone, updates and facts about
//! the computer.

mod pages;

use std::path::PathBuf;

use horizon_core::apps::{self, App};
use horizon_core::config::{self, Config, LAYOUTS};
use horizon_core::printers::{self, Printer};
use horizon_core::settings::{self, About, Choice, DefaultApps};
use horizon_core::startup::{self, StartupApp};
use horizon_core::storage::{self, Storage};
use horizon_core::system::{self, BluetoothDevice, Security, SoundOutput, Status, Volume, WifiNetwork};
use horizon_core::theme::{space, type_size, Mode, Palette, Scheme};
use horizon_ui as ui;
use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, space as gap, text, text_input, toggler,
    Column,
};
use iced::{Alignment, Element, Fill, Task};

fn main() -> iced::Result {
    ui::app(
        "Settings",
        (900.0, 620.0),
        Settings::new,
        Settings::update,
        Settings::view,
        |settings: &Settings| ui::iced_theme(settings.scheme),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    System,
    Storage,
    Performance,
    Network,
    Bluetooth,
    Printers,
    Personalisation,
    Apps,
    Accounts,
    Time,
    Accessibility,
    Security,
    Backup,
    Update,
    About,
}

impl Page {
    const ALL: [Page; 15] = [
        Page::System,
        Page::Storage,
        Page::Performance,
        Page::Network,
        Page::Bluetooth,
        Page::Printers,
        Page::Personalisation,
        Page::Apps,
        Page::Accounts,
        Page::Time,
        Page::Accessibility,
        Page::Security,
        Page::Backup,
        Page::Update,
        Page::About,
    ];

    fn name(self) -> &'static str {
        match self {
            Page::System => "System",
            Page::Storage => "Storage",
            Page::Performance => "Performance",
            Page::Network => "Network & internet",
            Page::Bluetooth => "Bluetooth & devices",
            Page::Printers => "Printers",
            Page::Personalisation => "Personalisation",
            Page::Apps => "Apps",
            Page::Accounts => "Accounts",
            Page::Time => "Time & language",
            Page::Accessibility => "Accessibility",
            Page::Security => "Privacy & security",
            Page::Backup => "Backup",
            Page::Update => "HorizonOS Update",
            Page::About => "About",
        }
    }

    /// `horizon-settings PAGE` opens at a page: wifi, bluetooth, ...
    fn from_word(word: &str) -> Option<Page> {
        Some(match word {
            "system" | "display" | "sound" | "power" | "battery" | "microphone" => Page::System,
            "storage" | "disk" | "cleanup" => Page::Storage,
            "performance" | "speed" | "memory" => Page::Performance,
            "security" | "privacy" | "firewall" | "lock" => Page::Security,
            "backup" | "restore" => Page::Backup,
            "network" | "wifi" | "airplane" | "hotspot" => Page::Network,
            "bluetooth" | "mouse" | "touchpad" => Page::Bluetooth,
            "printers" | "printer" | "print" => Page::Printers,
            "personalisation" | "personalization" | "theme" => Page::Personalisation,
            "apps" | "default-apps" | "startup" => Page::Apps,
            "accounts" | "password" => Page::Accounts,
            "time" | "language" | "keyboard" => Page::Time,
            "accessibility" | "text-size" => Page::Accessibility,
            "update" | "updates" => Page::Update,
            "about" | "rename" => Page::About,
            _ => return None,
        })
    }
}

/// A change to the whole computer that needs the user's password first.
#[derive(Debug, Clone, PartialEq)]
enum AdminChange {
    TimeZone(String),
    AutomaticTime(bool),
    DeviceName(String),
    CleanSystem,
    Firewall(bool),
    /// Let these apps through the firewall (and no others).
    FirewallApps(Vec<String>),
}

impl AdminChange {
    fn describe(&self) -> String {
        match self {
            AdminChange::TimeZone(zone) => format!("Change the time zone to {zone}"),
            AdminChange::AutomaticTime(true) => "Set the time automatically".into(),
            AdminChange::AutomaticTime(false) => "Stop setting the time automatically".into(),
            AdminChange::DeviceName(name) => format!("Rename this computer to {name}"),
            AdminChange::CleanSystem => "Delete kept update files and old system logs".into(),
            AdminChange::Firewall(true) => "Turn the firewall on".into(),
            AdminChange::Firewall(false) => "Turn the firewall off".into(),
            AdminChange::FirewallApps(_) => "Change which apps the firewall lets through".into(),
        }
    }

    fn run(self, password: &str) -> Result<(), String> {
        match self {
            AdminChange::TimeZone(zone) => settings::set_time_zone(password, &zone),
            AdminChange::AutomaticTime(on) => settings::set_automatic_time(password, on),
            AdminChange::DeviceName(name) => settings::set_device_name(password, &name),
            AdminChange::CleanSystem => storage::clean_system(password),
            AdminChange::Firewall(on) => horizon_core::security::set_firewall(password, on),
            AdminChange::FirewallApps(ids) => horizon_core::security::set_firewall_apps(password, &ids),
        }
    }
}

/// An installed app in the "Add a startup app" list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AppPick(App);

impl std::fmt::Display for AppPick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.name)
    }
}

/// Text sizes offered, as on Windows.
const TEXT_SIZES: [(f32, &str); 4] = [(1.0, "100%"), (1.25, "125%"), (1.5, "150%"), (1.75, "175%")];

/// A keyboard language in the "Add a language" list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LayoutChoice(&'static str, &'static str);

impl std::fmt::Display for LayoutChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// A time in minutes for the power settings; 0 is "Never".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Minutes(u32);

impl Minutes {
    const SCREEN: [u32; 8] = [1, 2, 3, 5, 10, 15, 30, 0];
    const SLEEP: [u32; 8] = [5, 10, 15, 20, 30, 60, 120, 0];

    fn list(choices: &[u32]) -> Vec<Minutes> {
        choices.iter().map(|&m| Minutes(m)).collect()
    }
}

impl std::fmt::Display for Minutes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            0 => f.write_str("Never"),
            1 => f.write_str("1 minute"),
            60 => f.write_str("1 hour"),
            m if m % 60 == 0 => write!(f, "{} hours", m / 60),
            m => write!(f, "{m} minutes"),
        }
    }
}

/// A default app choice, shown by name in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AppChoice(Choice);

impl std::fmt::Display for AppChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.name)
    }
}

#[derive(Debug, Clone)]
enum Message {
    Open(Page),
    Applied(Result<(), String>),
    // System
    StatusRead(Status),
    Volume(f32),
    VolumeReleased,
    Brightness(f32),
    BrightnessReleased,
    SetMuted(bool),
    SoundOutputsRead(Vec<SoundOutput>),
    SetSoundOutput(u32),
    SetDoNotDisturb(bool),
    SoundInputsRead(Vec<SoundOutput>),
    MicrophoneRead(Option<Volume>),
    MicrophoneVolume(f32),
    MicrophoneReleased,
    SetMicrophoneMuted(bool),
    SetSoundInput(u32),
    // Storage
    StorageRead(Storage),
    EmptyTrash,
    CleanTemporary,
    // Network
    AirplaneRead(Option<bool>),
    SetAirplane(bool),
    HotspotRead(Option<String>),
    HotspotName(String),
    HotspotPassword(String),
    StartHotspot,
    StopHotspot,
    SetWifi(bool),
    NetworksRead(Vec<WifiNetwork>),
    PickNetwork(String),
    WifiPassword(String),
    Connect,
    Connected(Result<(), String>),
    Disconnect(String),
    Forget(String),
    // Bluetooth
    SetBluetooth(bool),
    BluetoothRead(Vec<BluetoothDevice>),
    Scan,
    Scanned(Result<(), String>),
    BluetoothConnect(BluetoothDevice),
    BluetoothDisconnect(String),
    BluetoothForget(String),
    // Personalisation
    SetMode(Mode),
    SetGlass(bool),
    WallpapersRead(Vec<Thumbnail>),
    SetWallpaper(Option<PathBuf>),
    // Apps
    DefaultsRead(Vec<DefaultApps>),
    SetDefault(usize, AppChoice),
    StartupRead((Vec<StartupApp>, Vec<App>)),
    AddStartup(AppPick),
    SetStartup(String, bool),
    RemoveStartup(String),
    // Accessibility
    SetTextSize(f32),
    // Performance, Privacy & security, Backup, troubleshooter, accent
    Extra(pages::Extra),
    // About
    DeviceName(String),
    // Accounts
    CurrentPassword(String),
    NewPassword(String),
    RepeatPassword(String),
    ChangePassword,
    PasswordChanged(Result<(), String>),
    // Time
    TimeRead((String, bool)),
    ZonesRead(Vec<String>),
    Ask(AdminChange),
    AdminPassword(String),
    AdminConfirm,
    AdminCancel,
    AdminDone(Result<(), String>),
    // Kept in the settings file, applied by the desktop
    AddLayout(LayoutChoice),
    RemoveLayout(usize),
    MakeLayoutDefault(usize),
    SetHours24(bool),
    MouseSpeed(f32),
    MouseSpeedReleased,
    SetTapToClick(bool),
    SetNaturalScroll(bool),
    SetLeftHanded(bool),
    SetScreenOff(Minutes),
    SetSleepOnBattery(Minutes),
    SetSleepPluggedIn(Minutes),
    // Power mode
    PowerModeRead(Option<(String, Vec<String>)>),
    SetPowerMode(String),
    // Printers
    PrintersRead(Result<Vec<Printer>, String>),
    SetDefaultPrinter(String),
    TestPage(String),
    TestPrinted(Result<(), String>),
    // Update and About
    AboutRead(About),
    Run(&'static [&'static str]),
}

struct Settings {
    scheme: Scheme,
    glass: bool,
    mode: Mode,
    page: Page,
    busy: bool,
    problem: Option<String>,

    status: Status,
    volume: f32,
    brightness: f32,
    adjusting: bool,
    sound_outputs: Vec<SoundOutput>,
    sound_inputs: Vec<SoundOutput>,
    microphone: Option<Volume>,
    microphone_level: f32,

    storage: Option<Storage>,

    airplane: Option<bool>,
    /// The shared hotspot's name when it is on; `None` when off.
    hotspot: Option<String>,
    hotspot_name: String,
    hotspot_password: String,

    startup_apps: Vec<StartupApp>,
    installed_apps: Vec<App>,
    device_name: String,

    extra: pages::State,

    networks: Vec<WifiNetwork>,
    picked_network: Option<String>,
    wifi_password: String,
    wifi_problem: Option<String>,

    bluetooth_devices: Vec<BluetoothDevice>,
    scanning: bool,

    defaults: Vec<DefaultApps>,

    current_password: String,
    new_password: String,
    repeat_password: String,
    account_problem: Option<String>,
    password_changed: bool,

    time_zone: String,
    automatic_time: bool,
    zones: Vec<String>,
    asking: Option<AdminChange>,
    admin_password: String,
    admin_problem: Option<String>,

    about: Option<About>,

    wallpaper: Option<PathBuf>,
    wallpapers: Option<Vec<Thumbnail>>,

    /// Keyboard, mouse, power and clock settings, as saved.
    prefs: Config,
    power_mode: Option<(String, Vec<String>)>,
    printers: Option<Result<Vec<Printer>, String>>,
    printer_note: Option<String>,
}

impl Settings {
    fn new() -> (Self, Task<Message>) {
        let config = ui::load_config();
        let page = std::env::args()
            .nth(1)
            .and_then(|word| Page::from_word(&word))
            .unwrap_or(Page::System);
        let mut settings = Self {
            scheme: ui::scheme(&config),
            glass: config.appearance.glass,
            mode: config.appearance.mode,
            page,
            busy: false,
            problem: None,
            status: Status::default(),
            volume: 0.0,
            brightness: 0.0,
            adjusting: false,
            sound_outputs: Vec::new(),
            sound_inputs: Vec::new(),
            microphone: None,
            microphone_level: 0.0,
            storage: None,
            airplane: None,
            hotspot: None,
            hotspot_name: settings::about().device_name,
            hotspot_password: String::new(),
            startup_apps: Vec::new(),
            installed_apps: Vec::new(),
            device_name: String::new(),
            extra: Default::default(),
            networks: Vec::new(),
            picked_network: None,
            wifi_password: String::new(),
            wifi_problem: None,
            bluetooth_devices: Vec::new(),
            scanning: false,
            defaults: Vec::new(),
            current_password: String::new(),
            new_password: String::new(),
            repeat_password: String::new(),
            account_problem: None,
            password_changed: false,
            time_zone: String::new(),
            automatic_time: false,
            zones: Vec::new(),
            asking: None,
            admin_password: String::new(),
            admin_problem: None,
            about: None,
            wallpaper: config.appearance.wallpaper.clone(),
            wallpapers: None,
            prefs: config.clone(),
            power_mode: None,
            printers: None,
            printer_note: None,
        };
        let open = settings.open(page);
        (settings, open)
    }

    fn palette(&self) -> Palette {
        ui::palette(self.scheme, self.glass)
    }

    /// Shows `page` and reads what it shows.
    fn open(&mut self, page: Page) -> Task<Message> {
        self.page = page;
        self.problem = None;
        self.picked_network = None;
        self.wifi_problem = None;
        self.asking = None;
        let status = ui::background(system::status).map(Message::StatusRead);
        match page {
            Page::System => Task::batch([
                status,
                ui::background(system::sound_outputs).map(Message::SoundOutputsRead),
                ui::background(system::sound_inputs).map(Message::SoundInputsRead),
                ui::background(system::microphone).map(Message::MicrophoneRead),
                ui::background(printers::power_mode).map(Message::PowerModeRead),
            ]),
            Page::Storage => ui::background(storage::read).map(Message::StorageRead),
            Page::Performance => Task::batch([
                self.open_extra(page),
                ui::background(printers::power_mode).map(Message::PowerModeRead),
            ]),
            Page::Security | Page::Backup => self.open_extra(page),
            Page::Accessibility => Task::none(),
            Page::Printers => {
                self.printer_note = None;
                ui::background(printers::list).map(Message::PrintersRead)
            }
            Page::Network => Task::batch([
                status,
                ui::background(system::wifi_networks).map(Message::NetworksRead),
                ui::background(system::airplane_mode).map(Message::AirplaneRead),
                ui::background(system::hotspot).map(Message::HotspotRead),
                self.open_extra(page),
            ]),
            Page::Bluetooth => Task::batch([
                status,
                ui::background(system::bluetooth_devices).map(Message::BluetoothRead),
            ]),
            Page::Apps => Task::batch([
                ui::background(settings::default_apps).map(Message::DefaultsRead),
                ui::background(|| {
                    let mut installed = apps::discover(&apps::application_dirs());
                    installed.sort_by_key(|app| app.name.to_lowercase());
                    (startup::list(), installed)
                })
                .map(Message::StartupRead),
            ]),
            Page::Accounts => {
                self.password_changed = false;
                self.account_problem = None;
                Task::none()
            }
            Page::Time => {
                let zones = if self.zones.is_empty() {
                    ui::background(settings::time_zones).map(Message::ZonesRead)
                } else {
                    Task::none()
                };
                Task::batch([
                    ui::background(settings::time_settings).map(Message::TimeRead),
                    zones,
                ])
            }
            Page::Update | Page::About => ui::background(settings::about).map(Message::AboutRead),
            Page::Personalisation => ui::background(thumbnails).map(Message::WallpapersRead),
        }
    }

    /// Saves the keyboard, mouse, power and clock settings. The desktop
    /// notices the change within a few seconds.
    fn save_prefs(&mut self) {
        let prefs = self.prefs.clone();
        let saved = ui::save_config(|c| {
            c.keyboard = prefs.keyboard;
            c.mouse = prefs.mouse;
            c.power = prefs.power;
            c.clock = prefs.clock;
        });
        if let Err(problem) = saved {
            self.problem = Some(problem);
        }
    }

    /// Runs a change off the interface thread, then reads the page again.
    fn apply(&mut self, change: impl FnOnce() -> Result<(), String> + Send + 'static) -> Task<Message> {
        self.busy = true;
        self.problem = None;
        ui::background(change).map(Message::Applied)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Open(page) => return self.open(page),
            Message::Applied(result) => {
                self.busy = false;
                self.adjusting = false;
                if let Err(problem) = result {
                    self.problem = Some(problem);
                }
                return self.open(self.page);
            }

            Message::StatusRead(status) => {
                if !self.adjusting {
                    if let Some(volume) = status.volume {
                        self.volume = volume.level * 100.0;
                    }
                    if let Some(brightness) = status.brightness {
                        self.brightness = brightness;
                    }
                }
                self.status = status;
            }
            Message::Volume(level) => {
                self.adjusting = true;
                self.volume = level;
            }
            Message::VolumeReleased => {
                let level = self.volume / 100.0;
                return self.apply(move || system::set_volume(level));
            }
            Message::Brightness(level) => {
                self.adjusting = true;
                self.brightness = level;
            }
            Message::BrightnessReleased => {
                let level = self.brightness;
                return self.apply(move || system::set_brightness(level));
            }
            Message::SetMuted(muted) => return self.apply(move || system::set_muted(muted)),
            Message::SoundOutputsRead(outputs) => self.sound_outputs = outputs,
            Message::SetSoundOutput(id) => return self.apply(move || system::set_sound_output(id)),
            Message::SetDoNotDisturb(on) => return self.apply(move || system::set_do_not_disturb(on)),
            Message::SoundInputsRead(inputs) => self.sound_inputs = inputs,
            Message::MicrophoneRead(volume) => {
                if !self.adjusting {
                    if let Some(volume) = volume {
                        self.microphone_level = volume.level * 100.0;
                    }
                }
                self.microphone = volume;
            }
            Message::MicrophoneVolume(level) => {
                self.adjusting = true;
                self.microphone_level = level;
            }
            Message::MicrophoneReleased => {
                let level = self.microphone_level / 100.0;
                return self.apply(move || system::set_microphone_volume(level));
            }
            Message::SetMicrophoneMuted(muted) => {
                return self.apply(move || system::set_microphone_muted(muted));
            }
            Message::SetSoundInput(id) => return self.apply(move || system::set_sound_output(id)),

            Message::StorageRead(found) => {
                self.busy = false;
                self.storage = Some(found);
            }
            Message::EmptyTrash => return self.apply(storage::empty_trash),
            Message::CleanTemporary => return self.apply(storage::clean_temporary),

            Message::AirplaneRead(on) => self.airplane = on,
            Message::SetAirplane(on) => return self.apply(move || system::set_airplane_mode(on)),
            Message::HotspotRead(name) => self.hotspot = name,
            Message::HotspotName(name) => self.hotspot_name = name,
            Message::HotspotPassword(password) => self.hotspot_password = password,
            Message::StartHotspot => {
                let (name, password) = (
                    self.hotspot_name.trim().to_string(),
                    self.hotspot_password.clone(),
                );
                return self.apply(move || system::start_hotspot(&name, &password));
            }
            Message::StopHotspot => return self.apply(system::stop_hotspot),

            Message::StartupRead((startup_apps, installed)) => {
                self.startup_apps = startup_apps;
                self.installed_apps = installed;
            }
            Message::AddStartup(AppPick(app)) => return self.apply(move || startup::add(&app)),
            Message::SetStartup(id, on) => return self.apply(move || startup::set_on(&id, on)),
            Message::RemoveStartup(id) => return self.apply(move || startup::remove(&id)),

            Message::SetTextSize(size) => {
                self.prefs.appearance.text_size = size;
                if let Err(problem) = ui::save_config(|c| c.appearance.text_size = size) {
                    self.problem = Some(problem);
                }
            }
            Message::DeviceName(name) => self.device_name = name,
            Message::Extra(message) => return self.update_extra(message),

            Message::SetWifi(on) => return self.apply(move || system::set_wifi(on)),
            Message::NetworksRead(networks) => self.networks = networks,
            Message::PickNetwork(name) => {
                self.picked_network = (self.picked_network.as_ref() != Some(&name)).then_some(name);
                self.wifi_password.clear();
                self.wifi_problem = None;
            }
            Message::WifiPassword(password) => self.wifi_password = password,
            Message::Connect => {
                let Some(network) = self.picked().cloned() else {
                    return Task::none();
                };
                let password = self.wifi_password.clone();
                self.busy = true;
                self.wifi_problem = None;
                return ui::background(move || {
                    let password = (!password.is_empty()).then_some(password.as_str());
                    system::connect_wifi(&network, password)
                })
                .map(Message::Connected);
            }
            Message::Connected(result) => {
                self.busy = false;
                match result {
                    Ok(()) => {
                        self.picked_network = None;
                        return self.open(Page::Network);
                    }
                    // Shown right under the password field.
                    Err(problem) => {
                        self.wifi_password.clear();
                        self.wifi_problem = Some(problem);
                        return ui::background(system::wifi_networks).map(Message::NetworksRead);
                    }
                }
            }
            Message::Disconnect(name) => return self.apply(move || system::disconnect_wifi(&name)),
            Message::Forget(name) => return self.apply(move || system::forget_wifi(&name)),

            Message::SetBluetooth(on) => return self.apply(move || system::set_bluetooth(on)),
            Message::BluetoothRead(devices) => self.bluetooth_devices = devices,
            Message::Scan => {
                self.scanning = true;
                return ui::background(system::bluetooth_scan).map(Message::Scanned);
            }
            Message::Scanned(result) => {
                self.scanning = false;
                if let Err(problem) = result {
                    self.problem = Some(problem);
                }
                return ui::background(system::bluetooth_devices).map(Message::BluetoothRead);
            }
            Message::BluetoothConnect(device) => {
                return self.apply(move || system::bluetooth_connect(&device));
            }
            Message::BluetoothDisconnect(address) => {
                return self.apply(move || system::bluetooth_disconnect(&address));
            }
            Message::BluetoothForget(address) => {
                return self.apply(move || system::bluetooth_forget(&address));
            }

            Message::SetMode(mode) => {
                self.mode = mode;
                if let Err(problem) = ui::save_config(|c| c.appearance.mode = mode) {
                    self.problem = Some(problem);
                }
                self.scheme = ui::scheme(&ui::load_config());
            }
            Message::SetGlass(on) => {
                self.glass = on;
                if let Err(problem) = ui::save_config(|c| c.appearance.glass = on) {
                    self.problem = Some(problem);
                }
            }

            Message::WallpapersRead(found) => self.wallpapers = Some(found),
            Message::SetWallpaper(path) => {
                self.wallpaper = path.clone();
                if let Err(problem) = ui::save_config(|c| c.appearance.wallpaper = path) {
                    self.problem = Some(problem);
                }
            }

            Message::AddLayout(choice) => {
                if !self.prefs.keyboard.layouts.iter().any(|l| l == choice.0) {
                    self.prefs.keyboard.layouts.push(choice.0.to_string());
                    self.save_prefs();
                }
            }
            Message::RemoveLayout(index) => {
                if self.prefs.keyboard.layouts.len() > 1 && index < self.prefs.keyboard.layouts.len() {
                    self.prefs.keyboard.layouts.remove(index);
                    self.save_prefs();
                }
            }
            Message::MakeLayoutDefault(index) => {
                if index < self.prefs.keyboard.layouts.len() {
                    let layout = self.prefs.keyboard.layouts.remove(index);
                    self.prefs.keyboard.layouts.insert(0, layout);
                    self.save_prefs();
                }
            }
            Message::SetHours24(on) => {
                self.prefs.clock.hours_24 = on;
                self.save_prefs();
            }
            Message::MouseSpeed(speed) => self.prefs.mouse.speed = f64::from(speed),
            Message::MouseSpeedReleased => self.save_prefs(),
            Message::SetTapToClick(on) => {
                self.prefs.mouse.tap_to_click = on;
                self.save_prefs();
            }
            Message::SetNaturalScroll(on) => {
                self.prefs.mouse.natural_scroll = on;
                self.save_prefs();
            }
            Message::SetLeftHanded(on) => {
                self.prefs.mouse.left_handed = on;
                self.save_prefs();
            }
            Message::SetScreenOff(minutes) => {
                self.prefs.power.screen_off_minutes = minutes.0;
                self.save_prefs();
            }
            Message::SetSleepOnBattery(minutes) => {
                self.prefs.power.sleep_on_battery_minutes = minutes.0;
                self.save_prefs();
            }
            Message::SetSleepPluggedIn(minutes) => {
                self.prefs.power.sleep_plugged_in_minutes = minutes.0;
                self.save_prefs();
            }
            Message::PowerModeRead(mode) => self.power_mode = mode,
            Message::SetPowerMode(mode) => return self.apply(move || printers::set_power_mode(&mode)),
            Message::PrintersRead(found) => {
                self.busy = false;
                self.printers = Some(found);
            }
            Message::SetDefaultPrinter(name) => return self.apply(move || printers::set_default(&name)),
            Message::TestPage(name) => {
                self.busy = true;
                self.printer_note = None;
                return ui::background(move || printers::print_test_page(&name)).map(Message::TestPrinted);
            }
            Message::TestPrinted(result) => {
                self.busy = false;
                match result {
                    Ok(()) => self.printer_note = Some("The test page was sent to the printer.".into()),
                    Err(problem) => {
                        self.problem = Some(format!("The test page could not be printed: {problem}"))
                    }
                }
            }

            Message::DefaultsRead(defaults) => self.defaults = defaults,
            Message::SetDefault(index, choice) => {
                let Some(kind) = self.defaults.get(index).map(|d| d.kind) else {
                    return Task::none();
                };
                return self.apply(move || settings::set_default_app(&kind, &choice.0.id));
            }

            Message::CurrentPassword(text) => self.current_password = text,
            Message::NewPassword(text) => self.new_password = text,
            Message::RepeatPassword(text) => self.repeat_password = text,
            Message::ChangePassword => {
                self.password_changed = false;
                if self.new_password != self.repeat_password {
                    self.account_problem = Some("The new passwords are not the same.".into());
                    return Task::none();
                }
                let (current, new) = (self.current_password.clone(), self.new_password.clone());
                self.busy = true;
                self.account_problem = None;
                return ui::background(move || settings::change_password(&current, &new))
                    .map(Message::PasswordChanged);
            }
            Message::PasswordChanged(result) => {
                self.busy = false;
                match result {
                    Ok(()) => {
                        self.password_changed = true;
                        self.current_password.clear();
                        self.new_password.clear();
                        self.repeat_password.clear();
                    }
                    Err(problem) => {
                        self.current_password.clear();
                        self.account_problem = Some(problem);
                    }
                }
            }

            Message::TimeRead((zone, automatic)) => {
                self.time_zone = zone;
                self.automatic_time = automatic;
            }
            Message::ZonesRead(zones) => self.zones = zones,
            Message::Ask(change) => {
                self.asking = Some(change);
                self.admin_password.clear();
                self.admin_problem = None;
                return iced::widget::operation::focus("admin-password");
            }
            Message::AdminPassword(text) => self.admin_password = text,
            Message::AdminCancel => self.asking = None,
            Message::AdminConfirm => {
                let Some(change) = self.asking.clone() else {
                    return Task::none();
                };
                let password = self.admin_password.clone();
                self.busy = true;
                return ui::background(move || change.run(&password)).map(Message::AdminDone);
            }
            Message::AdminDone(result) => {
                self.busy = false;
                self.admin_password.clear();
                match result {
                    Ok(()) => {
                        self.asking = None;
                        self.device_name.clear();
                        return self.open(self.page);
                    }
                    Err(problem) => self.admin_problem = Some(problem),
                }
            }

            Message::AboutRead(about) => self.about = Some(about),
            Message::Run(command) => {
                if let Err(problem) = ui::spawn(command) {
                    self.problem = Some(problem);
                }
            }
        }
        Task::none()
    }

    fn picked(&self) -> Option<&WifiNetwork> {
        let name = self.picked_network.as_ref()?;
        self.networks.iter().find(|n| &n.name == name)
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.palette();
        let mut sidebar = Column::new()
            .spacing(2.0)
            .push(container(ui::title("Settings")).padding([space::SM, space::MD]));
        for page in Page::ALL {
            sidebar = sidebar.push(
                button(text(page.name()).size(type_size::BODY))
                    .width(Fill)
                    .padding([space::SM, space::MD])
                    .style(ui::list_button(p, page == self.page))
                    .on_press(Message::Open(page)),
            );
        }

        let page = match self.page {
            Page::System => self.system_page(p),
            Page::Storage => self.storage_page(p),
            Page::Performance => self.performance_page(p),
            Page::Security => self.security_page(p),
            Page::Backup => self.backup_page(p),
            Page::Accessibility => self.accessibility_page(p),
            Page::Network => self.network_page(p),
            Page::Bluetooth => self.bluetooth_page(p),
            Page::Printers => self.printers_page(p),
            Page::Personalisation => self.personalisation_page(p),
            Page::Apps => self.apps_page(p),
            Page::Accounts => self.accounts_page(p),
            Page::Time => self.time_page(p),
            Page::Update => self.update_page(p),
            Page::About => self.about_page(p),
        };
        let mut content = column![ui::heading(self.page.name())].spacing(space::LG);
        if let Some(problem) = &self.problem {
            content = content.push(ui::problem(p, problem.as_str()));
        }
        content = content.push(page);
        if let Some(ask) = self.admin_ask(p) {
            content = content.push(ask);
        }

        ui::window(
            p,
            row![
                container(sidebar).width(230).padding(space::MD),
                scrollable(
                    container(content)
                        .padding([space::LG, space::XL])
                        .max_width(680.0)
                )
                .width(Fill)
                .height(Fill),
            ],
        )
    }

    fn system_page(&self, p: Palette) -> Element<'_, Message> {
        let status = &self.status;
        let mut page = Column::new().spacing(space::MD);

        if status.brightness.is_some() {
            page = page.push(card(
                p,
                "Brightness",
                None,
                row![
                    slider(5.0..=100.0, self.brightness, Message::Brightness)
                        .on_release(Message::BrightnessReleased)
                        .width(220),
                    text(format!("{:.0}%", self.brightness))
                        .size(type_size::CAPTION + 1.0)
                        .width(40),
                ]
                .spacing(space::MD)
                .align_y(Alignment::Center),
            ));
        }

        match status.volume {
            Some(volume) => {
                page = page.push(card(
                    p,
                    "Volume",
                    None,
                    row![
                        slider(0.0..=100.0, self.volume, Message::Volume)
                            .on_release(Message::VolumeReleased)
                            .width(220),
                        text(format!("{:.0}%", self.volume))
                            .size(type_size::CAPTION + 1.0)
                            .width(40),
                        toggler(volume.muted)
                            .label("Mute")
                            .on_toggle(Message::SetMuted)
                            .size(20.0),
                    ]
                    .spacing(space::MD)
                    .align_y(Alignment::Center),
                ));
                let mut outputs = Column::new().spacing(2.0);
                for output in &self.sound_outputs {
                    outputs = outputs.push(
                        button(
                            row![
                                text(output.name.clone()).size(type_size::BODY).width(Fill),
                                text(if output.default { "In use" } else { "" })
                                    .size(type_size::CAPTION)
                                    .color(ui::color(p.accent)),
                            ]
                            .align_y(Alignment::Center),
                        )
                        .width(Fill)
                        .padding([space::SM, space::MD])
                        .style(ui::list_button(p, output.default))
                        .on_press_maybe((!output.default).then_some(Message::SetSoundOutput(output.id))),
                    );
                }
                page = page.push(block(p, "Play sound through", outputs.into()));
            }
            None => {
                page = page.push(card(
                    p,
                    "Sound",
                    Some("No sound device was found."),
                    gap::horizontal(),
                ))
            }
        }

        if let Some(microphone) = self.microphone {
            page = page.push(self.microphone_settings(p, microphone));
        }

        if let Some(quiet) = status.do_not_disturb {
            page = page.push(card(
                p,
                "Do not disturb",
                Some("Hide notification pop-ups. They are still listed (Win+N)."),
                toggler(quiet).on_toggle(Message::SetDoNotDisturb).size(20.0),
            ));
        }

        if let Some(battery) = status.battery {
            let state = if battery.charging {
                "Charging"
            } else {
                "On battery"
            };
            page = page.push(card(
                p,
                "Battery",
                Some(state),
                text(format!("{}%", battery.percent)).size(type_size::TITLE),
            ));
        }
        page = page.push(self.power_settings(p, status.battery.is_some()));
        page.into()
    }

    /// Power mode, and when the screen turns off and the computer sleeps.
    fn power_settings(&self, p: Palette, laptop: bool) -> Element<'_, Message> {
        let power = &self.prefs.power;
        let mut list = Column::new().spacing(space::SM);
        if let Some((current, modes)) = &self.power_mode {
            if modes.len() > 1 {
                let mut choices = row![].spacing(space::SM);
                for mode in modes {
                    choices = choices.push(
                        button(text(printers::power_mode_name(mode)).size(type_size::BODY))
                            .padding([space::SM, space::MD])
                            .style(chosen_style(p, mode == current))
                            .on_press(Message::SetPowerMode(mode.clone())),
                    );
                }
                list = list.push(text("Power mode").size(type_size::BODY));
                list = list.push(choices);
            }
        }
        let choice = |label: &'static str, choices: &[u32], value: u32, on: fn(Minutes) -> Message| {
            row![
                text(label).size(type_size::BODY).width(Fill),
                pick_list(Minutes::list(choices), Some(Minutes(value)), on).width(170),
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center)
        };
        list = list.push(choice(
            "Turn off the screen after",
            &Minutes::SCREEN,
            power.screen_off_minutes,
            Message::SetScreenOff,
        ));
        if laptop {
            list = list.push(choice(
                "On battery, sleep after",
                &Minutes::SLEEP,
                power.sleep_on_battery_minutes,
                Message::SetSleepOnBattery,
            ));
        }
        list = list.push(choice(
            if laptop {
                "Plugged in, sleep after"
            } else {
                "Sleep after"
            },
            &Minutes::SLEEP,
            power.sleep_plugged_in_minutes,
            Message::SetSleepPluggedIn,
        ));
        list = list.push(ui::note(
            p,
            "Counted from the last time you used the keyboard or mouse. A playing video keeps the screen on.",
        ));
        block(p, "Power & sleep", list.into())
    }

    fn network_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);
        if let Some(airplane) = self.airplane {
            page = page.push(card(
                p,
                "Airplane mode",
                Some("Turn off Wi-Fi, Bluetooth and every other radio."),
                toggler(airplane)
                    .on_toggle_maybe((!self.busy).then_some(Message::SetAirplane))
                    .size(20.0),
            ));
        }
        let Some(wifi_on) = self.status.wifi else {
            page = page.push(card(
                p,
                "Wi-Fi",
                Some("This computer has no Wi-Fi. A network cable works without settings."),
                gap::horizontal(),
            ));
            return page.push(self.network_extra(p)).push(advanced_network(p)).into();
        };
        page = page.push(card(
            p,
            "Wi-Fi",
            None,
            toggler(wifi_on)
                .on_toggle_maybe((!self.busy).then_some(Message::SetWifi))
                .size(20.0),
        ));
        if wifi_on {
            let mut list = Column::new().spacing(2.0);
            if self.networks.is_empty() {
                list = list.push(ui::note(p, "Looking for networks\u{2026}"));
            }
            for network in &self.networks {
                let picked = self.picked_network.as_ref() == Some(&network.name);
                let mut detail = format!("Signal {}%", network.signal);
                if network.active {
                    detail = format!("Connected \u{00b7} {detail}");
                } else if network.security != Security::Open {
                    detail = format!("Secured \u{00b7} {detail}");
                }
                list = list.push(
                    button(
                        column![
                            text(network.name.clone()).size(type_size::BODY),
                            text(detail)
                                .size(type_size::CAPTION)
                                .color(ui::color(p.text_muted)),
                        ]
                        .spacing(2.0),
                    )
                    .width(Fill)
                    .padding([space::SM, space::MD])
                    .style(ui::list_button(p, picked || network.active))
                    .on_press(Message::PickNetwork(network.name.clone())),
                );
                if picked {
                    list = list.push(self.network_actions(p, network));
                }
            }
            page = page.push(block(p, "Networks", list.into()));
            page = page.push(self.hotspot_settings(p));
        }
        page.push(self.network_extra(p)).push(advanced_network(p)).into()
    }

    /// Connect (with the password field and any problem right under it), or
    /// Disconnect and Forget.
    fn network_actions<'a>(&'a self, p: Palette, network: &'a WifiNetwork) -> Element<'a, Message> {
        let mut actions = Column::new().spacing(space::SM).padding([space::SM, space::MD]);
        if network.active {
            actions = actions.push(
                row![
                    ui::secondary(p, "Disconnect", Some(Message::Disconnect(network.name.clone()))),
                    ui::secondary(p, "Forget", Some(Message::Forget(network.name.clone()))),
                ]
                .spacing(space::SM),
            );
            return actions.into();
        }
        let needs_password = network.security == Security::Password && !network.saved;
        if network.security == Security::Enterprise {
            return actions
                .push(ui::note(
                    p,
                    "Company network: use Advanced network settings below.",
                ))
                .into();
        }
        if needs_password {
            actions = actions.push(
                text_input("Password", &self.wifi_password)
                    .secure(true)
                    .on_input(Message::WifiPassword)
                    .on_submit(Message::Connect)
                    .padding(space::SM)
                    .style(ui::field(p)),
            );
        }
        if let Some(problem) = &self.wifi_problem {
            actions = actions.push(ui::problem(p, problem.as_str()));
        }
        let ready = !self.busy && (!needs_password || !self.wifi_password.is_empty());
        let mut buttons = row![ui::primary(
            p,
            if self.busy {
                "Connecting\u{2026}"
            } else {
                "Connect"
            },
            ready.then_some(Message::Connect)
        )]
        .spacing(space::SM);
        if network.saved {
            buttons = buttons.push(ui::secondary(
                p,
                "Forget",
                Some(Message::Forget(network.name.clone())),
            ));
        }
        actions.push(buttons).into()
    }

    fn bluetooth_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);
        let Some(on) = self.status.bluetooth else {
            return page
                .push(card(
                    p,
                    "Bluetooth",
                    Some("This computer has no Bluetooth."),
                    gap::horizontal(),
                ))
                .push(self.mouse_settings(p))
                .into();
        };
        page = page.push(card(
            p,
            "Bluetooth",
            Some("Headphones, speakers, mice, keyboards and phones."),
            toggler(on)
                .on_toggle_maybe((!self.busy).then_some(Message::SetBluetooth))
                .size(20.0),
        ));
        if on {
            let mut list = Column::new().spacing(2.0);
            if self.bluetooth_devices.is_empty() {
                list = list.push(ui::note(
                    p,
                    "No devices yet. Put the device in pairing mode and press Search.",
                ));
            }
            for device in &self.bluetooth_devices {
                let state = if device.connected {
                    "Connected"
                } else if device.paired {
                    "Paired"
                } else {
                    "Not paired"
                };
                let mut actions = row![].spacing(space::SM);
                if device.connected {
                    actions = actions.push(ui::secondary(
                        p,
                        "Disconnect",
                        Some(Message::BluetoothDisconnect(device.address.clone())),
                    ));
                } else {
                    actions = actions.push(ui::primary(
                        p,
                        "Connect",
                        (!self.busy).then_some(Message::BluetoothConnect(device.clone())),
                    ));
                }
                if device.paired {
                    actions = actions.push(ui::secondary(
                        p,
                        "Remove",
                        Some(Message::BluetoothForget(device.address.clone())),
                    ));
                }
                list = list.push(
                    row![
                        column![
                            text(device.name.clone()).size(type_size::BODY),
                            text(state)
                                .size(type_size::CAPTION)
                                .color(ui::color(p.text_muted)),
                        ]
                        .spacing(2.0)
                        .width(Fill),
                        actions,
                    ]
                    .padding([space::SM, space::MD])
                    .align_y(Alignment::Center),
                );
            }
            page = page.push(block(p, "Devices", list.into()));
            page = page.push(
                row![
                    ui::secondary(
                        p,
                        if self.scanning {
                            "Searching\u{2026}"
                        } else {
                            "Search for devices"
                        },
                        (!self.scanning).then_some(Message::Scan)
                    ),
                    ui::secondary(
                        p,
                        "More Bluetooth settings",
                        Some(Message::Run(&["blueman-manager"]))
                    ),
                ]
                .spacing(space::SM),
            );
        }
        page = page.push(self.mouse_settings(p));
        page.into()
    }

    fn mouse_settings(&self, p: Palette) -> Element<'_, Message> {
        let mouse = &self.prefs.mouse;
        let line = |label: &'static str, explanation: &'static str, control: Element<'static, Message>| {
            row![
                column![text(label).size(type_size::BODY), ui::note(p, explanation)]
                    .spacing(2.0)
                    .width(Fill),
                control
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center)
        };
        let speed = slider(-1.0..=1.0, mouse.speed as f32, Message::MouseSpeed)
            .step(0.1_f32)
            .on_release(Message::MouseSpeedReleased)
            .width(200);
        let list = column![
            line("Pointer speed", "How far the pointer moves.", speed.into()),
            line(
                "Tap to click",
                "Touchpad: tap with one finger to click, two fingers to right-click.",
                toggler(mouse.tap_to_click)
                    .on_toggle(Message::SetTapToClick)
                    .size(20.0)
                    .into(),
            ),
            line(
                "Content follows the fingers",
                "Touchpad: drag two fingers up to scroll down, as on Windows.",
                toggler(mouse.natural_scroll)
                    .on_toggle(Message::SetNaturalScroll)
                    .size(20.0)
                    .into(),
            ),
            line(
                "Left-handed",
                "Swap the left and right mouse buttons.",
                toggler(mouse.left_handed)
                    .on_toggle(Message::SetLeftHanded)
                    .size(20.0)
                    .into(),
            ),
        ]
        .spacing(space::MD);
        block(p, "Mouse & touchpad", list.into())
    }

    fn printers_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);
        let mut list = Column::new().spacing(space::XS);
        match &self.printers {
            None => list = list.push(ui::note(p, "Looking for printers\u{2026}")),
            Some(Err(problem)) => list = list.push(ui::problem(p, problem.as_str())),
            Some(Ok(found)) if found.is_empty() => {
                list = list.push(ui::note(
                    p,
                    "No printer found. Turn the printer on, and connect it to the same Wi-Fi network as \
                     this computer, or with a USB cable. It appears here by itself; then press Refresh.",
                ));
            }
            Some(Ok(found)) => {
                for printer in found {
                    let mut detail = printer.state.clone();
                    if printer.default {
                        detail = if detail.is_empty() {
                            "Default".into()
                        } else {
                            format!("Default \u{00b7} {detail}")
                        };
                    }
                    let mut buttons = row![].spacing(space::SM);
                    if !printer.default {
                        buttons = buttons.push(ui::secondary(
                            p,
                            "Make default",
                            (!self.busy).then(|| Message::SetDefaultPrinter(printer.name.clone())),
                        ));
                    }
                    buttons = buttons.push(ui::secondary(
                        p,
                        "Print test page",
                        (!self.busy).then(|| Message::TestPage(printer.name.clone())),
                    ));
                    list = list.push(
                        row![
                            column![
                                text(printer.title.clone()).size(type_size::BODY),
                                ui::note(p, detail)
                            ]
                            .spacing(2.0)
                            .width(Fill),
                            buttons,
                        ]
                        .padding([space::SM, 0.0])
                        .align_y(Alignment::Center),
                    );
                }
            }
        }
        page = page.push(block(p, "Printers", list.into()));
        if let Some(note) = &self.printer_note {
            page = page.push(ui::note(p, note.as_str()));
        }
        page = page.push(ui::secondary(
            p,
            "Refresh",
            (!self.busy).then_some(Message::Open(Page::Printers)),
        ));
        page = page.push(ui::note(
            p,
            "Most printers from the last ten years work without a driver: apps such as LibreOffice and \
             Firefox list them in their Print window. Press Ctrl+P to print.",
        ));
        page = page.push(card(
            p,
            "Advanced printer settings",
            Some("Add a printer by its address, older printers that need a driver, and print queues."),
            ui::secondary(
                p,
                "Open",
                Some(Message::Run(&["xdg-open", "http://localhost:631/"])),
            ),
        ));
        page.into()
    }

    fn personalisation_page(&self, p: Palette) -> Element<'_, Message> {
        let mut modes = row![].spacing(space::SM);
        for mode in [Mode::Light, Mode::Dark, Mode::Auto] {
            let label = match mode {
                Mode::Auto => "Auto (light by day)",
                other => other.label(),
            };
            modes = modes.push(
                button(text(label).size(type_size::BODY))
                    .padding([space::SM, space::LG])
                    .style(chosen_style(p, mode == self.mode))
                    .on_press(Message::SetMode(mode)),
            );
        }
        column![
            block(p, "Colours", modes.into()),
            block(p, "Accent colour", self.accent_choices(p)),
            block(p, "Wallpaper", self.wallpaper_choices(p)),
            card(
                p,
                "Glass",
                Some("See-through taskbar, menus and windows. Turn off for plain colours."),
                toggler(self.glass).on_toggle(Message::SetGlass).size(20.0),
            ),
            card(
                p,
                "Classic desktop",
                Some("A simpler desktop for computers where the HorizonOS one has trouble."),
                ui::secondary(p, "Choose in Welcome", Some(Message::Run(&["horizon-welcome"]))),
            ),
        ]
        .spacing(space::MD)
        .into()
    }

    fn wallpaper_choices(&self, p: Palette) -> Element<'_, Message> {
        let Some(found) = &self.wallpapers else {
            return ui::note(p, "Finding pictures\u{2026}");
        };
        let choice = |picture: Element<'static, Message>, chosen: bool, pick: Option<PathBuf>| {
            button(picture)
                .padding(3)
                .style(chosen_style(p, chosen))
                .on_press(Message::SetWallpaper(pick))
        };
        let sky = container(
            text("HorizonOS")
                .size(type_size::CAPTION)
                .color(iced::Color::WHITE),
        )
        .center_x(THUMB.0 as f32)
        .center_y(THUMB.1 as f32)
        .style(|_| container::Style {
            background: Some(
                iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
                    .add_stop(0.0, iced::Color::from_rgb8(0x1B, 0x3A, 0x6B))
                    .add_stop(1.0, iced::Color::from_rgb8(0xE8, 0x9A, 0x5B))
                    .into(),
            ),
            ..container::Style::default()
        });
        let mut grid = row![choice(sky.into(), self.wallpaper.is_none(), None)].spacing(space::SM);
        for thumb in found {
            let picture = iced::widget::image(thumb.handle.clone())
                .width(THUMB.0 as f32)
                .height(THUMB.1 as f32);
            grid = grid.push(choice(
                picture.into(),
                self.wallpaper.as_ref() == Some(&thumb.path),
                Some(thumb.path.clone()),
            ));
        }
        let hint = if found.is_empty() {
            "Put pictures in your Pictures folder to use them as the wallpaper."
        } else {
            "Pictures from your Pictures folder. Add more there."
        };
        column![grid.wrap(), ui::note(p, hint)].spacing(space::SM).into()
    }

    fn apps_page(&self, p: Palette) -> Element<'_, Message> {
        let mut list = Column::new().spacing(space::SM);
        if self.defaults.is_empty() {
            list = list.push(ui::note(p, "Reading apps\u{2026}"));
        }
        for (index, default) in self.defaults.iter().enumerate() {
            let choices: Vec<AppChoice> = default.choices.iter().cloned().map(AppChoice).collect();
            let current = default.current.map(|i| AppChoice(default.choices[i].clone()));
            let control: Element<'_, Message> = if choices.is_empty() {
                ui::note(p, "No app installed for this")
            } else {
                pick_list(choices, current, move |choice| Message::SetDefault(index, choice))
                    .placeholder("Choose an app")
                    .width(240)
                    .into()
            };
            list = list.push(
                row![
                    text(default.kind.label).size(type_size::BODY).width(Fill),
                    control
                ]
                .align_y(Alignment::Center)
                .padding([space::XS, space::MD]),
            );
        }
        column![
            block(p, "Default apps", list.into()),
            self.startup_settings(p),
            card(
                p,
                "Install and remove apps",
                Some("Find apps for work, school and fun."),
                ui::secondary(p, "Open Software", Some(Message::Run(&["horizon-store"]))),
            ),
        ]
        .spacing(space::MD)
        .into()
    }

    fn accounts_page(&self, p: Palette) -> Element<'_, Message> {
        let input = |placeholder: &'static str, value: &str, on_input: fn(String) -> Message| {
            text_input(placeholder, value)
                .secure(true)
                .on_input(on_input)
                .on_submit(Message::ChangePassword)
                .padding(space::SM)
                .width(320)
                .style(ui::field(p))
        };
        let mut form = column![
            input(
                "Current password",
                &self.current_password,
                Message::CurrentPassword
            ),
            input("New password", &self.new_password, Message::NewPassword),
            input(
                "Type the new password again",
                &self.repeat_password,
                Message::RepeatPassword
            ),
        ]
        .spacing(space::SM);
        if let Some(problem) = &self.account_problem {
            form = form.push(ui::problem(p, problem.as_str()));
        }
        if self.password_changed {
            form = form.push(ui::note(
                p,
                "Your password is changed. Use it next time you sign in.",
            ));
        }
        let ready = !self.busy
            && !self.current_password.is_empty()
            && !self.new_password.is_empty()
            && !self.repeat_password.is_empty();
        form = form.push(ui::primary(
            p,
            "Change password",
            ready.then_some(Message::ChangePassword),
        ));
        column![
            card(
                p,
                "Your account",
                Some("You sign in, unlock the screen and install updates with this password."),
                text(settings::user_name()).size(type_size::BODY + 2.0),
            ),
            block(p, "Change password", form.into()),
        ]
        .spacing(space::MD)
        .into()
    }

    fn time_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);
        page = page.push(self.keyboard_settings(p));
        page = page.push(card(
            p,
            "24-hour clock",
            Some("13:45 instead of 1:45 PM on the taskbar."),
            toggler(self.prefs.clock.hours_24)
                .on_toggle(Message::SetHours24)
                .size(20.0),
        ));
        page = page.push(card(
            p,
            "Set the time automatically",
            Some("From the internet, when connected."),
            toggler(self.automatic_time)
                .on_toggle(|on| Message::Ask(AdminChange::AutomaticTime(on)))
                .size(20.0),
        ));
        let current = (!self.time_zone.is_empty()).then(|| self.time_zone.clone());
        page = page.push(card(
            p,
            "Time zone",
            None,
            pick_list(self.zones.clone(), current, |zone| {
                Message::Ask(AdminChange::TimeZone(zone))
            })
            .placeholder("Choose")
            .width(260),
        ));
        page.into()
    }

    fn keyboard_settings(&self, p: Palette) -> Element<'_, Message> {
        let layouts = &self.prefs.keyboard.layouts;
        let mut list = Column::new().spacing(space::XS);
        for (index, layout) in layouts.iter().enumerate() {
            let mut buttons = row![].spacing(space::SM);
            if index > 0 {
                buttons = buttons.push(ui::secondary(
                    p,
                    "Make default",
                    Some(Message::MakeLayoutDefault(index)),
                ));
            }
            if layouts.len() > 1 {
                buttons = buttons.push(ui::secondary(p, "Remove", Some(Message::RemoveLayout(index))));
            }
            let mut name = config::layout_name(layout);
            if index == 0 {
                name.push_str(" (default)");
            }
            list = list.push(
                row![text(name).size(type_size::BODY).width(Fill), buttons]
                    .padding([space::XS, 0.0])
                    .align_y(Alignment::Center),
            );
        }
        let more: Vec<LayoutChoice> = LAYOUTS
            .iter()
            .filter(|(id, _, _)| !layouts.iter().any(|l| l == id))
            .map(|(id, name, _)| LayoutChoice(id, name))
            .collect();
        if layouts.len() < 4 {
            list = list.push(
                pick_list(more, None::<LayoutChoice>, Message::AddLayout)
                    .placeholder("Add a language")
                    .width(280),
            );
        }
        list = list.push(ui::note(
            p,
            "Switch between them with Alt+Shift or Win+Space, or click the language on the taskbar.",
        ));
        block(p, "Keyboard languages", list.into())
    }

    /// The password question for a change to the whole computer, under
    /// whichever page asked for it.
    fn admin_ask(&self, p: Palette) -> Option<Element<'_, Message>> {
        let change = self.asking.as_ref()?;
        let mut ask = column![
            ui::note(
                p,
                "This changes the whole computer. Type your password to allow it."
            ),
            text_input("Password", &self.admin_password)
                .id("admin-password")
                .secure(true)
                .on_input(Message::AdminPassword)
                .on_submit(Message::AdminConfirm)
                .padding(space::SM)
                .width(320)
                .style(ui::field(p)),
        ]
        .spacing(space::SM);
        if let Some(problem) = &self.admin_problem {
            ask = ask.push(ui::problem(p, problem.as_str()));
        }
        ask = ask.push(
            row![
                ui::primary(
                    p,
                    if self.busy { "Working\u{2026}" } else { "Allow" },
                    (!self.busy && !self.admin_password.is_empty()).then_some(Message::AdminConfirm)
                ),
                ui::secondary(p, "Cancel", Some(Message::AdminCancel)),
            ]
            .spacing(space::SM),
        );
        Some(block_owned(p, change.describe(), ask.into()))
    }

    fn microphone_settings(&self, p: Palette, microphone: Volume) -> Element<'_, Message> {
        let mut list = Column::new().spacing(space::SM);
        list = list.push(
            row![
                slider(0.0..=100.0, self.microphone_level, Message::MicrophoneVolume)
                    .on_release(Message::MicrophoneReleased)
                    .width(220),
                text(format!("{:.0}%", self.microphone_level))
                    .size(type_size::CAPTION + 1.0)
                    .width(40),
                toggler(microphone.muted)
                    .label("Mute")
                    .on_toggle(Message::SetMicrophoneMuted)
                    .size(20.0),
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center),
        );
        if self.sound_inputs.len() > 1 {
            for input in &self.sound_inputs {
                list = list.push(
                    button(
                        row![
                            text(input.name.clone()).size(type_size::BODY).width(Fill),
                            text(if input.default { "In use" } else { "" })
                                .size(type_size::CAPTION)
                                .color(ui::color(p.accent)),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .width(Fill)
                    .padding([space::SM, space::MD])
                    .style(ui::list_button(p, input.default))
                    .on_press_maybe((!input.default).then_some(Message::SetSoundInput(input.id))),
                );
            }
        }
        block(p, "Microphone", list.into())
    }

    fn hotspot_settings(&self, p: Palette) -> Element<'_, Message> {
        let content: Element<'_, Message> = match &self.hotspot {
            Some(name) => column![
                ui::note(
                    p,
                    format!(
                        "On: phones and laptops can join \u{201c}{name}\u{201d} to use this computer's internet."
                    )
                ),
                ui::secondary(p, "Turn off", (!self.busy).then_some(Message::StopHotspot)),
            ]
            .spacing(space::SM)
            .into(),
            None => {
                let ready = !self.busy
                    && !self.hotspot_name.trim().is_empty()
                    && self.hotspot_password.chars().count() >= 8;
                column![
                    ui::note(
                        p,
                        "Share this computer's internet (from a cable) with phones and other computers over Wi-Fi."
                    ),
                    row![
                        text_input("Network name", &self.hotspot_name)
                            .on_input(Message::HotspotName)
                            .padding(space::SM)
                            .width(200)
                            .style(ui::field(p)),
                        text_input("Password (8 or more)", &self.hotspot_password)
                            .on_input(Message::HotspotPassword)
                            .on_submit(Message::StartHotspot)
                            .padding(space::SM)
                            .width(200)
                            .style(ui::field(p)),
                        ui::primary(p, "Turn on", ready.then_some(Message::StartHotspot)),
                    ]
                    .spacing(space::SM)
                    .align_y(Alignment::Center),
                ]
                .spacing(space::SM)
                .into()
            }
        };
        block(p, "Mobile hotspot", content)
    }

    fn startup_settings(&self, p: Palette) -> Element<'_, Message> {
        let mut list = Column::new().spacing(space::XS);
        if self.startup_apps.is_empty() {
            list = list.push(ui::note(p, "No app starts by itself when you sign in."));
        }
        for app in &self.startup_apps {
            list = list.push(
                row![
                    text(app.name.clone()).size(type_size::BODY).width(Fill),
                    ui::secondary(p, "Remove", Some(Message::RemoveStartup(app.id.clone()))),
                    toggler(app.on)
                        .on_toggle({
                            let id = app.id.clone();
                            move |on| Message::SetStartup(id.clone(), on)
                        })
                        .size(20.0),
                ]
                .spacing(space::MD)
                .padding([space::XS, 0.0])
                .align_y(Alignment::Center),
            );
        }
        let more: Vec<AppPick> = self
            .installed_apps
            .iter()
            .filter(|app| !self.startup_apps.iter().any(|s| s.id == app.id))
            .cloned()
            .map(AppPick)
            .collect();
        list = list.push(
            pick_list(more, None::<AppPick>, Message::AddStartup)
                .placeholder("Add an app")
                .width(280),
        );
        list = list.push(ui::note(
            p,
            "These apps open by themselves when you sign in. Fewer startup apps make the computer ready sooner.",
        ));
        block(p, "Startup apps", list.into())
    }

    fn storage_page(&self, p: Palette) -> Element<'_, Message> {
        let Some(found) = &self.storage else {
            return ui::note(p, "Measuring\u{2026} This can take a minute on a hard drive.");
        };
        let used = found.total.saturating_sub(found.free);
        let fraction = if found.total > 0 {
            used as f32 / found.total as f32
        } else {
            0.0
        };
        let bar = iced::widget::progress_bar(0.0..=1.0, fraction).girth(10);
        let summary = column![
            text(format!(
                "{} used \u{00b7} {} free of {}",
                ui::human_size(used),
                ui::human_size(found.free),
                ui::human_size(found.total)
            ))
            .size(type_size::BODY),
            bar,
        ]
        .spacing(space::SM);
        let line =
            |name: &'static str, explanation: &'static str, size: u64, action: Element<'static, Message>| {
                row![
                    column![
                        text(format!("{name} \u{00b7} {}", ui::human_size(size))).size(type_size::BODY),
                        ui::note(p, explanation)
                    ]
                    .spacing(2.0)
                    .width(Fill),
                    action
                ]
                .spacing(space::MD)
                .padding([space::XS, 0.0])
                .align_y(Alignment::Center)
            };
        let idle = !self.busy;
        let cleanup = column![
            line(
                "Recycle Bin",
                "Files you deleted. Emptying it deletes them for good.",
                found.trash,
                ui::secondary(
                    p,
                    "Empty",
                    (idle && found.trash > 0).then_some(Message::EmptyTrash)
                ),
            ),
            line(
                "Temporary files",
                "Kept by apps to work faster; they make them again when needed.",
                found.temporary,
                ui::secondary(
                    p,
                    "Delete",
                    (idle && found.temporary > 0).then_some(Message::CleanTemporary)
                ),
            ),
            line(
                "Update files",
                "Copies of updates and apps that are already installed, and old system logs.",
                found.packages,
                ui::secondary(
                    p,
                    "Delete",
                    (idle && found.packages > 0).then_some(Message::Ask(AdminChange::CleanSystem))
                ),
            ),
            line(
                "Downloads",
                "Look through it in Files and delete what you no longer need.",
                found.downloads,
                ui::secondary(p, "Open", Some(Message::Run(&["xdg-open", "Downloads"]))),
            ),
        ]
        .spacing(space::XS);
        column![
            block(p, "This computer's disk", summary.into()),
            block(p, "Free up space", cleanup.into()),
            row![
                ui::secondary(p, "Refresh", idle.then_some(Message::Open(Page::Storage))),
                ui::secondary(p, "Disks", Some(Message::Run(&["gnome-disks"]))),
                ui::secondary(p, "What uses space", Some(Message::Run(&["baobab"]))),
            ]
            .spacing(space::SM),
        ]
        .spacing(space::MD)
        .into()
    }

    fn accessibility_page(&self, p: Palette) -> Element<'_, Message> {
        let mut sizes = row![].spacing(space::SM);
        for (size, label) in TEXT_SIZES {
            sizes = sizes.push(
                button(text(label).size(type_size::BODY))
                    .padding([space::SM, space::LG])
                    .style(chosen_style(
                        p,
                        (self.prefs.appearance.text_size - size).abs() < 0.01,
                    ))
                    .on_press(Message::SetTextSize(size)),
            );
        }
        column![
            block(
                p,
                "Text size",
                column![
                    sizes,
                    ui::note(
                        p,
                        "Makes text and buttons bigger in apps. Apps you open next use it; sign out and in again for all of them."
                    ),
                ]
                .spacing(space::SM)
                .into()
            ),
            card(
                p,
                "Transparency effects",
                Some("See-through taskbar, menus and windows. Turn off for solid colours that are easier to read."),
                toggler(self.glass).on_toggle(Message::SetGlass).size(20.0),
            ),
            card(
                p,
                "Dark mode",
                Some("Light text on dark backgrounds, easier on the eyes at night."),
                toggler(self.mode == Mode::Dark)
                    .on_toggle(|on| Message::SetMode(if on { Mode::Dark } else { Mode::Light }))
                    .size(20.0),
            ),
            card(
                p,
                "Mouse and touchpad",
                Some("Pointer speed, left-handed buttons and tap to click."),
                ui::secondary(p, "Open", Some(Message::Open(Page::Bluetooth))),
            ),
            card(
                p,
                "Magnifier",
                Some("Zoom in on the page in Firefox and most apps: Ctrl and + (plus); Ctrl and - to zoom out."),
                gap::horizontal(),
            ),
        ]
        .spacing(space::MD)
        .into()
    }

    fn update_page(&self, p: Palette) -> Element<'_, Message> {
        let version = self
            .about
            .as_ref()
            .map_or_else(settings::horizon_version, |a| a.horizon.clone());
        column![
            card(
                p,
                "HorizonOS",
                Some(
                    "Updates come from the internet or from a downloaded file. Your files and apps are kept."
                ),
                text(format!("Version {version}")).size(type_size::BODY + 2.0),
            ),
            row![ui::primary(
                p,
                "Check for updates",
                Some(Message::Run(&["horizon-updates"]))
            )],
        ]
        .spacing(space::MD)
        .into()
    }

    fn about_page(&self, p: Palette) -> Element<'_, Message> {
        let Some(about) = &self.about else {
            return ui::note(p, "Reading\u{2026}");
        };
        let line = |label: &'static str, value: String| {
            row![
                text(label)
                    .size(type_size::BODY)
                    .color(ui::color(p.text_muted))
                    .width(180),
                text(value).size(type_size::BODY),
            ]
            .padding([space::XS, space::MD])
        };
        let facts = column![
            line("Device name", about.device_name.clone()),
            line("Processor", about.processor.clone()),
            line("Memory", ui::human_size(about.memory)),
            line(
                "Disk",
                format!(
                    "{} free of {}",
                    ui::human_size(about.disk_free),
                    ui::human_size(about.disk_total)
                )
            ),
            line("HorizonOS", about.horizon.clone()),
            line("Linux", about.linux.clone()),
        ]
        .spacing(2.0);
        let rename = row![
            text_input("New name, e.g. Living-Room-PC", &self.device_name)
                .on_input(Message::DeviceName)
                .on_submit(Message::Ask(AdminChange::DeviceName(self.device_name.clone())))
                .padding(space::SM)
                .width(280)
                .style(ui::field(p)),
            ui::secondary(
                p,
                "Rename",
                (!self.device_name.trim().is_empty())
                    .then(|| Message::Ask(AdminChange::DeviceName(self.device_name.trim().to_string())))
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        column![
            block(p, "This computer", facts.into()),
            block(
                p,
                "Rename this computer",
                column![
                    ui::note(
                        p,
                        "The name other computers, phones and printers see on the network."
                    ),
                    rename
                ]
                .spacing(space::SM)
                .into()
            ),
            row![
                ui::secondary(p, "System Information", Some(Message::Run(&["horizon-sysinfo"]))),
                ui::secondary(
                    p,
                    "Device Manager",
                    Some(Message::Run(&["horizon-sysinfo", "devices"]))
                ),
                ui::secondary(p, "Task Manager", Some(Message::Run(&["xfce4-taskmanager"]))),
                ui::secondary(p, "Disks", Some(Message::Run(&["gnome-disks"]))),
                ui::secondary(p, "Partitions (GParted)", Some(Message::Run(&["gparted"]))),
            ]
            .spacing(space::SM),
        ]
        .spacing(space::MD)
        .into()
    }
}

/// One setting in a card: its name and an explanation on the left, the
/// control on the right.
fn card<'a>(
    p: Palette,
    name: &'a str,
    explanation: Option<&'a str>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut words = column![text(name).size(type_size::BODY).font(ui::MEDIUM)].spacing(2.0);
    if let Some(explanation) = explanation {
        words = words.push(ui::note(p, explanation));
    }
    container(
        row![words.width(Fill), control.into()]
            .spacing(space::LG)
            .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([space::MD, space::LG])
    .style(move |_| ui::card(p))
    .into()
}

/// A card with a name on top and `content` below it.
fn block<'a>(p: Palette, name: &'a str, content: Element<'a, Message>) -> Element<'a, Message> {
    container(column![text(name).size(type_size::BODY).font(ui::MEDIUM), content].spacing(space::SM))
        .width(Fill)
        .padding([space::MD, space::LG])
        .style(move |_| ui::card(p))
        .into()
}

fn block_owned<'a>(p: Palette, name: String, content: Element<'a, Message>) -> Element<'a, Message> {
    container(column![text(name).size(type_size::BODY).font(ui::MEDIUM), content].spacing(space::SM))
        .width(Fill)
        .padding([space::MD, space::LG])
        .style(move |_| ui::card(p))
        .into()
}

fn advanced_network<'a>(p: Palette) -> Element<'a, Message> {
    card(
        p,
        "Advanced network settings",
        Some("VPN, fixed addresses, company Wi-Fi and mobile broadband."),
        ui::secondary(p, "Open", Some(Message::Run(&["nm-connection-editor"]))),
    )
}

/// A button in a row of choices: the chosen one in the accent colour.
fn chosen_style(p: Palette, chosen: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |theme, status| {
        if chosen {
            ui::accent_button(p)(theme, status)
        } else {
            ui::card_button(p)(theme, status)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn pages_open_by_name() {
        assert_eq!(Page::from_word("wifi"), Some(Page::Network));
        assert_eq!(Page::from_word("updates"), Some(Page::Update));
        assert_eq!(Page::from_word("nonsense"), None);
        for page in Page::ALL {
            assert!(!page.name().is_empty());
        }
    }
}

/// Size of a wallpaper preview.
const THUMB: (u32, u32) = (150, 94);
/// How many pictures the wallpaper page shows.
const MAX_THUMBS: usize = 12;

#[derive(Debug, Clone)]
struct Thumbnail {
    path: PathBuf,
    handle: iced::widget::image::Handle,
}

/// Small previews of the pictures that can be the wallpaper. They are made
/// small here so a page of big photos does not fill the memory.
fn thumbnails() -> Vec<Thumbnail> {
    horizon_core::desktop::wallpaper_choices()
        .into_iter()
        .filter_map(|path| {
            let picture = image::open(&path).ok()?;
            let small = picture
                .resize_to_fill(THUMB.0, THUMB.1, image::imageops::FilterType::Triangle)
                .to_rgba8();
            let (width, height) = small.dimensions();
            let handle = iced::widget::image::Handle::from_rgba(width, height, small.into_raw());
            Some(Thumbnail { path, handle })
        })
        .take(MAX_THUMBS)
        .collect()
}
