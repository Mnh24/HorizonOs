//! HorizonOS Settings: one window for the computer's settings, laid out like
//! Settings on Windows: pages on the left, their settings on the right.
//!
//! Quick settings (the Wi-Fi and sound icons on the taskbar) cover the
//! everyday switches; this app has everything, including what needs more
//! room: default apps, the password, the time zone, updates and facts about
//! the computer.

use std::path::PathBuf;

use horizon_core::settings::{self, About, Choice, DefaultApps};
use horizon_core::system::{self, BluetoothDevice, Security, SoundOutput, Status, WifiNetwork};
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
    Network,
    Bluetooth,
    Personalisation,
    Apps,
    Accounts,
    Time,
    Update,
    About,
}

impl Page {
    const ALL: [Page; 9] = [
        Page::System,
        Page::Network,
        Page::Bluetooth,
        Page::Personalisation,
        Page::Apps,
        Page::Accounts,
        Page::Time,
        Page::Update,
        Page::About,
    ];

    fn name(self) -> &'static str {
        match self {
            Page::System => "System",
            Page::Network => "Network & internet",
            Page::Bluetooth => "Bluetooth & devices",
            Page::Personalisation => "Personalisation",
            Page::Apps => "Apps",
            Page::Accounts => "Accounts",
            Page::Time => "Time & language",
            Page::Update => "HorizonOS Update",
            Page::About => "About",
        }
    }

    /// `horizon-settings PAGE` opens at a page: wifi, bluetooth, ...
    fn from_word(word: &str) -> Option<Page> {
        Some(match word {
            "system" | "display" | "sound" => Page::System,
            "network" | "wifi" => Page::Network,
            "bluetooth" => Page::Bluetooth,
            "personalisation" | "personalization" | "theme" => Page::Personalisation,
            "apps" | "default-apps" => Page::Apps,
            "accounts" | "password" => Page::Accounts,
            "time" => Page::Time,
            "update" | "updates" => Page::Update,
            "about" => Page::About,
            _ => return None,
        })
    }
}

/// A change to the whole computer that needs the user's password first.
#[derive(Debug, Clone, PartialEq)]
enum AdminChange {
    TimeZone(String),
    AutomaticTime(bool),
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
    // Network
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
            ]),
            Page::Network => Task::batch([
                status,
                ui::background(system::wifi_networks).map(Message::NetworksRead),
            ]),
            Page::Bluetooth => Task::batch([
                status,
                ui::background(system::bluetooth_devices).map(Message::BluetoothRead),
            ]),
            Page::Apps => ui::background(settings::default_apps).map(Message::DefaultsRead),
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
                return ui::background(move || match change {
                    AdminChange::TimeZone(zone) => settings::set_time_zone(&password, &zone),
                    AdminChange::AutomaticTime(on) => settings::set_automatic_time(&password, on),
                })
                .map(Message::AdminDone);
            }
            Message::AdminDone(result) => {
                self.busy = false;
                self.admin_password.clear();
                match result {
                    Ok(()) => {
                        self.asking = None;
                        return self.open(Page::Time);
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
            Page::Network => self.network_page(p),
            Page::Bluetooth => self.bluetooth_page(p),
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
        page.into()
    }

    fn network_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);
        let Some(wifi_on) = self.status.wifi else {
            page = page.push(card(
                p,
                "Wi-Fi",
                Some("This computer has no Wi-Fi. A network cable works without settings."),
                gap::horizontal(),
            ));
            return page.push(advanced_network(p)).into();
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
        }
        page.push(advanced_network(p)).into()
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
        if let Some(change) = &self.asking {
            let what = match change {
                AdminChange::TimeZone(zone) => format!("Change the time zone to {zone}"),
                AdminChange::AutomaticTime(true) => "Set the time automatically".to_string(),
                AdminChange::AutomaticTime(false) => "Stop setting the time automatically".to_string(),
            };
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
                        "Allow",
                        (!self.busy && !self.admin_password.is_empty()).then_some(Message::AdminConfirm)
                    ),
                    ui::secondary(p, "Cancel", Some(Message::AdminCancel)),
                ]
                .spacing(space::SM),
            );
            page = page.push(block_owned(p, what, ask.into()));
        }
        page.into()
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
        column![
            block(p, "This computer", facts.into()),
            row![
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
