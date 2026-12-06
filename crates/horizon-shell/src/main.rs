//! The HorizonOS desktop shell.
//!
//! It runs in two modes that share all state and views:
//!
//! - **Session** (`--session`): the real desktop. The taskbar, the wallpaper
//!   and the open panel are separate Wayland layer-shell surfaces that the
//!   compositor places around the user's windows.
//! - **Preview** (the default): the whole desktop drawn in one ordinary
//!   window, so the shell can be developed on any Linux desktop.
//!
//! Startup never waits for the disk: the first frame is drawn from a small
//! cache file, and the full scan for apps runs on a background thread.

mod icons;
mod ipc;
mod style;
mod view;
mod windows;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Local};
use horizon_core::apps::{self, App};
use horizon_core::catalog::Catalog;
use horizon_core::config::Config;
use horizon_core::desktop::{self, DesktopItem};
use horizon_core::search;
use horizon_core::system::{self, BluetoothDevice, Notification, Security, SoundOutput, Status, WifiNetwork};
use horizon_core::theme::{self, Mode, Palette, Scheme};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::{image, operation, svg};
use iced::{window, Color, Font, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings};
use iced_layershell::settings::{LayerShellSettings, Settings};
use iced_layershell::to_layer_message;

const SEARCH_ID: &str = "start-search";

const USAGE: &str = "\
horizon-shell: the HorizonOS desktop shell (preview mode)

Usage: horizon-shell [OPTIONS]

Options:
  --session                  Run as the real desktop (needs a Wayland compositor
                             with layer-shell); without it, run in a preview window
  --mode <auto|light|dark>   Use this theme for this run, without saving it
  --toggle <start|quick>     Ask the shell that is already running to open or close
                             a panel, then exit (used for the Windows key)
  --open <start|quick>       Start with a panel already open
  --search <TEXT>            Start with the Start menu open, searching for TEXT
  -h, --help                 Show this help
";

fn main() -> iced::Result {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            print!("{USAGE}");
            return Ok(());
        }
        Err(problem) => {
            eprintln!("horizon-shell: {problem}\n\n{USAGE}");
            std::process::exit(2);
        }
    };

    if let Some(panel) = options.toggle {
        if let Err(problem) = ipc::send_toggle(panel) {
            eprintln!("horizon-shell: could not reach the running shell: {problem}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if options.session {
        return run_session(options);
    }
    iced::application(move || Shell::new(options.clone()), Shell::update, view::desktop)
        .title("HorizonOS")
        .theme(|shell: &Shell| shell.theme.clone())
        .subscription(Shell::subscription)
        .default_font(Font::with_name("Inter"))
        .window_size((1280.0, 800.0))
        .antialiasing(true)
        .run()
}

/// Runs as the desktop itself. The first surface is the taskbar; it reserves
/// its height so that windows never cover it.
fn run_session(options: Options) -> iced::Result {
    let taskbar = LayerShellSettings {
        anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Top,
        size: Some((0, view::TASKBAR_HEIGHT as u32)),
        exclusive_zone: view::TASKBAR_HEIGHT as i32,
        keyboard_interactivity: KeyboardInteractivity::None,
        ..LayerShellSettings::default()
    };
    let result = iced_layershell::daemon(
        move || Shell::new(options.clone()),
        "horizon-shell",
        Shell::update,
        view::surface,
    )
    .theme(|shell: &Shell, _surface| shell.theme.clone())
    // Surfaces are see-through where nothing is drawn, so the panel layer
    // can cover the screen and still show the windows behind it.
    .style(|shell: &Shell, _theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: style::color(shell.palette().text),
    })
    .subscription(Shell::subscription)
    .settings(Settings {
        layer_settings: taskbar,
        default_font: Font::with_name("Inter"),
        antialiasing: true,
        ..Settings::default()
    })
    .run();
    if let Err(problem) = result {
        eprintln!("horizon-shell: could not start the session: {problem}");
        std::process::exit(1);
    }
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Options {
    session: bool,
    toggle: Option<Panel>,
    mode: Option<Mode>,
    open: Panel,
    search: String,
}

impl Options {
    /// `Ok(None)` means the user asked for help.
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
            match arg.as_str() {
                "-h" | "--help" => return Ok(None),
                "--session" => options.session = true,
                "--mode" => {
                    options.mode = Some(match value("--mode")?.as_str() {
                        "auto" => Mode::Auto,
                        "light" => Mode::Light,
                        "dark" => Mode::Dark,
                        other => return Err(format!("unknown mode '{other}'")),
                    })
                }
                "--toggle" => {
                    let word = value("--toggle")?;
                    options.toggle = Some(ipc::parse(&word).ok_or(format!("unknown panel '{word}'"))?);
                }
                "--open" => {
                    options.open = match value("--open")?.as_str() {
                        "start" => Panel::Start,
                        "quick" => Panel::Quick,
                        other => return Err(format!("unknown panel '{other}'")),
                    }
                }
                "--search" => {
                    options.search = value("--search")?;
                    options.open = Panel::Start;
                }
                other => return Err(format!("unknown option '{other}'")),
            }
        }
        Ok(Some(options))
    }
}

/// The panel currently floating above the desktop, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Panel {
    #[default]
    None,
    Start,
    Quick,
    /// A short message for the user, such as a launch failure.
    Notice,
    /// Only asked for (Win+N): quick settings open at the Notifications
    /// page, so the shell's panel is then `Quick`.
    Notifications,
    /// Every open window as a big card (Win+Tab).
    TaskView,
    /// The same, while Alt is held after Alt+Tab: letting go of Alt
    /// switches to the chosen window.
    Switcher,
}

/// The desktop's right-click menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopAction {
    NewFolder,
    Terminal,
    OpenFolder,
    Wallpaper,
    Settings,
}

impl DesktopAction {
    pub const ALL: [DesktopAction; 5] = [
        DesktopAction::NewFolder,
        DesktopAction::OpenFolder,
        DesktopAction::Terminal,
        DesktopAction::Wallpaper,
        DesktopAction::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DesktopAction::NewFolder => "New folder",
            DesktopAction::Terminal => "Open in Terminal",
            DesktopAction::OpenFolder => "Open the Desktop folder",
            DesktopAction::Wallpaper => "Change wallpaper",
            DesktopAction::Settings => "Settings",
        }
    }
}

/// Ways to end the session from the Start menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Power {
    Lock,
    Sleep,
    SignOut,
    ShutDown,
    Restart,
}

impl Power {
    /// The command that does it. The login service lets the person at the
    /// computer sleep, restart and shut down without a password.
    fn command(self) -> &'static str {
        match self {
            Power::Lock => "horizon-lock",
            // Locks first, so the computer never wakes up unlocked (the
            // session's horizon-lock --on-sleep does it too, when running).
            Power::Sleep => "horizon-lock; systemctl suspend",
            // Ending the compositor ends the session; labwc in the classic desktop.
            Power::SignOut => "horizon-comp --quit || labwc --exit",
            Power::ShutDown => "systemctl poweroff",
            Power::Restart => "systemctl reboot",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Power::Lock => "Lock",
            Power::Sleep => "Sleep",
            Power::SignOut => "Sign out",
            Power::ShutDown => "Shut down",
            Power::Restart => "Restart",
        }
    }
}

/// The text field for a Wi-Fi password in quick settings.
const PASSWORD_ID: &str = "wifi-password";

/// An app's own icon, loaded from the icon directories.
enum AppIcon {
    Vector(svg::Handle),
    Raster(image::Handle),
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Tick,
    /// The taskbar's language button: switch keyboard language.
    NextLayout,
    /// A command for the compositor: `show-desktop`, `desktop 2`, ...
    Comp(String),
    Thumbnails(std::collections::HashMap<u32, iced::widget::image::Handle>),
    /// The watcher read the system state and it differs from before.
    StatusChanged(Status),
    /// Session mode: a surface is ready to be drawn on and take input.
    SurfaceOpened(window::Id),
    /// The background scan finished. `None` means the cache was up to date.
    Scanned(Option<Catalog>),
    Toggle(Panel),
    ClosePanel,
    Query(String),
    MoveSelection(isize),
    /// Left/Right and Tab in Task View.
    MoveSideways(isize),
    /// Enter in Task View.
    ChooseWindow,
    SwitchTo(u32),
    CloseWindow(u32),
    /// Alt was let go (ends Alt+Tab).
    AltReleased,
    LaunchSelected,
    Launch(String),
    CycleMode,
    ToggleGlass,
    Power(Power),
    /// Start a HorizonOS program, such as Settings, and close the panel.
    Run(&'static [&'static str]),
    /// The power button in the Start menu: show or hide its choices.
    TogglePowerMenu,
    /// A click on the empty desktop: unselect, close the menu.
    DesktopClick,
    DesktopSelect(usize),
    DesktopOpen(usize),
    /// A right-click on the desktop.
    DesktopMenu,
    DesktopAction(DesktopAction),
    /// The system state was read in the background.
    StatusRead(Status),
    NetworksRead(Vec<WifiNetwork>),
    /// A change to the system finished, or failed with this message.
    Applied(Result<(), String>),
    SetWifi(bool),
    SetBluetooth(bool),
    ToggleMute,
    /// The volume slider moved (0 to 100). It is applied when released.
    Volume(f32),
    VolumeReleased,
    Brightness(f32),
    BrightnessReleased,
    /// Opens a page of quick settings, or goes back to the main page.
    OpenPage(QuickPage),
    PickNetwork(String),
    Password(String),
    Connect,
    /// Joining a Wi-Fi network finished.
    WifiJoined(Result<(), String>),
    WifiDisconnect(String),
    WifiForget(String),
    BluetoothRead(Vec<BluetoothDevice>),
    /// The search for nearby Bluetooth devices finished.
    BluetoothScanned,
    PickDevice(String),
    BluetoothConnect(String),
    BluetoothDisconnect(String),
    BluetoothForget(String),
    /// Opens Blueman, for what quick settings does not cover.
    BluetoothMore,
    SoundOutputsRead(Vec<SoundOutput>),
    SetSoundOutput(u32),
    NotificationsRead(Vec<Notification>),
    SetDoNotDisturb(bool),
    /// Remove these notifications from the list.
    ClearNotifications(Vec<u32>),
    /// Text typed while the Start menu is open and its search field does not
    /// have the keyboard yet: it goes into the search field.
    TypeAhead(String),
    /// The window manager's list of open windows changed.
    WindowsChanged(Vec<windows::Window>),
    /// A taskbar button was clicked; the key is from [`Shell::taskbar_entries`].
    TaskbarClick(String),
}

/// The pages of quick settings. Wi-Fi, Bluetooth and Sound open from the
/// arrow next to their tile, as on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickPage {
    #[default]
    Main,
    Wifi,
    Bluetooth,
    Sound,
    Notifications,
}

/// One taskbar button: a pinned app, or an app that is not pinned but has
/// windows open.
pub struct TaskbarEntry<'a> {
    /// Identifies the button in [`Message::TaskbarClick`].
    pub key: String,
    pub app: Option<&'a App>,
    pub label: String,
    pub windows: Vec<&'a windows::Window>,
}

struct Shell {
    config: Config,
    /// Where `config` is saved. `None` when the mode came from `--mode`, so a
    /// one-off run never overwrites the user's choice.
    config_path: Option<PathBuf>,
    /// When the config file last changed, to notice changes made in the
    /// Settings app.
    config_changed: Option<std::time::SystemTime>,
    apps: Vec<App>,
    /// True when no installed apps were found and `apps` is the sample set.
    sample_apps: bool,
    /// True until the first scan for apps has finished.
    scanning: bool,
    /// Icon images by app id, for the apps that ship one.
    app_icons: HashMap<String, AppIcon>,
    now: DateTime<Local>,
    scheme: Scheme,
    theme: Theme,
    panel: Panel,
    query: String,
    selected: usize,
    /// Network, sound, brightness, Bluetooth and battery, as last read.
    status: Status,
    /// True while a background read of `status` is running.
    reading_status: bool,
    /// Slider positions, 0 to 100. They follow `status` except while the
    /// user is dragging them.
    volume: f32,
    brightness: f32,
    adjusting: bool,
    /// The open page of quick settings.
    page: QuickPage,
    /// Whether the Start menu shows Sleep, Sign out, Restart and Shut down.
    power_menu: bool,
    /// The Desktop folder and the icons of what is in it.
    desktop_dir: Option<PathBuf>,
    desktop_items: Vec<DesktopItem>,
    desktop_selected: Option<usize>,
    /// Where the desktop's right-click menu is open.
    desktop_menu: Option<iced::Point>,
    /// The user's wallpaper picture, loaded.
    wallpaper_image: Option<(PathBuf, image::Handle)>,
    /// Notifications on the Notifications page, newest first.
    notifications: Vec<Notification>,
    /// Settings pages the Start menu search finds.
    shortcuts: Vec<App>,
    /// The keyboard language in use and how many there are, as the
    /// compositor last wrote them.
    keyboard: (String, usize),
    /// Virtual desktops: the current one, and their names.
    desktops: (usize, Vec<String>),
    networks: Vec<WifiNetwork>,
    /// The network chosen in the list: its buttons and password field show.
    picked: Option<String>,
    password: String,
    /// Why joining the picked network failed, shown under its password field.
    wifi_problem: Option<String>,
    bluetooth_devices: Vec<BluetoothDevice>,
    /// True while looking for nearby Bluetooth devices.
    bluetooth_scanning: bool,
    /// The Bluetooth device chosen in the list.
    picked_device: Option<String>,
    sound_outputs: Vec<SoundOutput>,
    /// True while connecting to a network or applying another change.
    busy: bool,
    /// Why the last change failed, shown in quick settings.
    problem: Option<String>,
    /// The open app windows, in the order they were opened.
    windows: Vec<windows::Window>,
    /// Window ids, the most recently active first (the Alt+Tab order).
    recent: Vec<u32>,
    /// Calculator, file and web results for the Start search.
    search_extras: Vec<App>,
    /// The screen is being recorded: the taskbar shows a stop button.
    pub recording: bool,
    /// Pictures of the open windows for Task View, by window id.
    pub thumbnails: std::collections::HashMap<u32, iced::widget::image::Handle>,
    /// The chosen card in Task View and Alt+Tab.
    switch_selected: usize,
    /// The text shown by `Panel::Notice`.
    notice: String,
    /// True when running as layer-shell surfaces rather than in a window.
    session: bool,
    /// Session mode: the full-screen background surface.
    wallpaper_surface: Option<window::Id>,
    /// Session mode: the surface that holds the open panel, if one is open.
    panel_surface: Option<window::Id>,
}

impl Shell {
    fn new(options: Options) -> (Self, Task<Message>) {
        let mut notice = String::new();
        let mut config_path = Config::default_path();
        let mut config = match config_path.as_deref().map(Config::load) {
            Some(Ok(config)) => config,
            Some(Err(problem)) => {
                // Keep the broken file untouched so the user can repair it.
                notice = format!("Using default settings: {problem}");
                config_path = None;
                Config::default()
            }
            None => Config::default(),
        };
        if let Some(mode) = options.mode {
            config.appearance.mode = mode;
            config_path = None;
        }

        // One small file read; the scan for changes happens off-thread.
        let cache_path = Catalog::default_cache_path();
        let cached = cache_path.as_deref().and_then(Catalog::load);

        let now = Local::now();
        let scheme = theme::resolve(config.appearance.mode, &config.appearance.schedule, now.time());
        let mut shell = Self {
            config_changed: config_path.as_deref().and_then(modified),
            config,
            config_path,
            apps: Vec::new(),
            sample_apps: false,
            scanning: cached.is_none(),
            app_icons: HashMap::new(),
            now,
            scheme,
            theme: iced_theme(scheme),
            panel: Panel::None,
            query: String::new(),
            selected: 0,
            status: Status::default(),
            reading_status: true,
            volume: 0.0,
            brightness: 0.0,
            adjusting: false,
            page: QuickPage::Main,
            power_menu: false,
            notifications: Vec::new(),
            shortcuts: apps::settings_shortcuts(),
            keyboard: read_keyboard(),
            desktops: read_desktops(),
            desktop_dir: desktop::desktop_dir(),
            desktop_items: Vec::new(),
            desktop_selected: None,
            desktop_menu: None,
            wallpaper_image: None,
            wifi_problem: None,
            bluetooth_devices: Vec::new(),
            bluetooth_scanning: false,
            picked_device: None,
            sound_outputs: Vec::new(),
            networks: Vec::new(),
            picked: None,
            password: String::new(),
            busy: false,
            problem: None,
            windows: Vec::new(),
            recent: Vec::new(),
            search_extras: Vec::new(),
            recording: false,
            thumbnails: Default::default(),
            switch_selected: 0,
            notice,
            session: options.session,
            wallpaper_surface: None,
            panel_surface: None,
        };
        if let Some(catalog) = &cached {
            shell.set_catalog(catalog);
        }
        let wallpaper = if shell.session {
            let (id, open) = Message::layershell_open(NewLayerShellSettings {
                layer: Layer::Background,
                anchor: Anchor::all(),
                // -1: stretch under the taskbar instead of stopping above it.
                exclusive_zone: Some(-1),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..NewLayerShellSettings::default()
            });
            shell.wallpaper_surface = Some(id);
            open
        } else {
            Task::none()
        };
        let first_panel = if shell.notice.is_empty() {
            options.open
        } else {
            Panel::Notice
        };
        shell.refresh_desktop();
        shell.refresh_wallpaper();
        let opened = shell.open(first_panel);
        if first_panel == Panel::Start && !options.search.is_empty() {
            shell.query = options.search.clone();
            shell.update_search_extras();
        }
        let task = Task::batch([
            wallpaper,
            opened,
            refresh_catalog(cached, cache_path),
            background(system::status).map(Message::StatusRead),
        ]);
        (shell, task)
    }

    fn set_catalog(&mut self, catalog: &Catalog) {
        self.sample_apps = catalog.apps.is_empty();
        self.apps = if self.sample_apps {
            sample_apps_catalog()
        } else {
            catalog.apps.clone()
        };
        self.app_icons = catalog
            .icons
            .iter()
            .map(|(id, path)| {
                let is_svg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                let icon = if is_svg {
                    AppIcon::Vector(svg::Handle::from_path(path))
                } else {
                    AppIcon::Raster(image::Handle::from_path(path))
                };
                (id.clone(), icon)
            })
            .collect();
        self.selected = 0;
    }

    fn palette(&self) -> Palette {
        let appearance = &self.config.appearance;
        let mut palette = self.scheme.palette().with_accent(
            &appearance.accent,
            self.scheme == horizon_core::theme::Scheme::Dark,
        );
        if appearance.premium {
            palette = palette.premium();
        }
        if !appearance.glass {
            palette.solid()
        } else if frosted() {
            palette.frosted()
        } else {
            palette
        }
    }

    fn results(&self) -> Vec<&App> {
        // The calculator's answer first, then apps, settings pages, files,
        // and searching the web last, as Windows search orders them.
        let (calculation, rest) = match self.search_extras.first() {
            Some(first) if first.id == "search:calc" => (Some(first), &self.search_extras[1..]),
            _ => (None, &self.search_extras[..]),
        };
        let mut found: Vec<&App> = calculation.into_iter().collect();
        found.extend(apps::search(&self.apps, &self.query));
        if !self.query.trim().is_empty() {
            found.extend(apps::search(&self.shortcuts, &self.query).into_iter().take(4));
        }
        found.extend(rest);
        found
    }

    /// The calculator, file and web results for the current query.
    fn update_search_extras(&mut self) {
        let query = self.query.trim();
        self.search_extras.clear();
        if query.is_empty() {
            return;
        }
        self.search_extras.extend(search::calculation(query));
        self.search_extras.extend(search::files(query));
        self.search_extras.extend(search::web(query));
    }

    /// The apps pinned to the taskbar and the Start menu: the configured
    /// ones that are installed, or the first few apps when none of them are.
    fn pinned_apps(&self) -> Vec<&App> {
        let pinned: Vec<&App> = self
            .config
            .taskbar
            .pinned
            .iter()
            .filter_map(|id| self.apps.iter().find(|app| &app.id == id))
            .collect();
        if pinned.is_empty() {
            self.apps.iter().take(6).collect()
        } else {
            pinned
        }
    }

    /// The open windows for Task View and Alt+Tab, the most recently used
    /// first.
    pub fn switch_windows(&self) -> Vec<&windows::Window> {
        let mut list: Vec<&windows::Window> = self.windows.iter().collect();
        list.sort_by_key(|w| {
            self.recent
                .iter()
                .position(|id| *id == w.id)
                .unwrap_or(usize::MAX)
        });
        list
    }

    /// The app a window belongs to, for its icon.
    pub fn app_of(&self, window: &windows::Window) -> Option<&App> {
        self.apps
            .iter()
            .find(|app| windows::belongs_to(&window.app_id, &app.id, &app.name))
    }

    /// The taskbar buttons: pinned apps first, then other apps with open
    /// windows, in the order their first window opened.
    fn taskbar_entries(&self) -> Vec<TaskbarEntry<'_>> {
        let mut entries: Vec<TaskbarEntry<'_>> = self
            .pinned_apps()
            .into_iter()
            .map(|app| TaskbarEntry {
                key: format!("app:{}", app.id),
                app: Some(app),
                label: app.name.clone(),
                windows: Vec::new(),
            })
            .collect();
        for window in &self.windows {
            let owner = entries.iter_mut().find(|entry| {
                entry
                    .app
                    .is_some_and(|app| windows::belongs_to(&window.app_id, &app.id, &app.name))
                    || (entry.app.is_none() && entry.key == format!("window:{}", window.app_id))
            });
            if let Some(entry) = owner {
                entry.windows.push(window);
                continue;
            }
            let app = self
                .apps
                .iter()
                .find(|app| windows::belongs_to(&window.app_id, &app.id, &app.name));
            entries.push(TaskbarEntry {
                key: match app {
                    Some(app) => format!("app:{}", app.id),
                    None => format!("window:{}", window.app_id),
                },
                app,
                label: app.map_or_else(|| window.title.clone(), |app| app.name.clone()),
                windows: vec![window],
            });
        }
        entries
    }

    /// What a click on a taskbar button does, as on Windows: start the app if
    /// it has no window; minimise its window if that is the active one;
    /// otherwise bring its window forward, or the next one if it has several.
    fn taskbar_click(&mut self, key: &str) -> Task<Message> {
        let entries = self.taskbar_entries();
        let Some(entry) = entries.iter().find(|entry| entry.key == key) else {
            return Task::none();
        };
        let request = match entry.windows.as_slice() {
            [] => None,
            [only] if only.active => Some(windows::Request::Minimize(only.id)),
            [only] => Some(windows::Request::Activate(only.id)),
            several => {
                let next = match several.iter().position(|w| w.active) {
                    Some(active) => several[(active + 1) % several.len()],
                    None => several
                        .iter()
                        .find(|w| !w.minimized)
                        .copied()
                        .unwrap_or(several[0]),
                };
                Some(windows::Request::Activate(next.id))
            }
        };
        match (request, entry.app.map(|app| app.id.clone())) {
            (Some(request), _) => {
                windows::request(request);
                self.open(Panel::None)
            }
            (None, Some(id)) => self.launch(&id),
            (None, None) => Task::none(),
        }
    }

    /// True while the Start menu is showing search results.
    fn searching(&self) -> bool {
        self.panel == Panel::Start && !self.query.trim().is_empty()
    }

    fn focus_search(&self) -> Task<Message> {
        if self.panel == Panel::Start {
            operation::focus(SEARCH_ID)
        } else {
            Task::none()
        }
    }

    fn refresh_scheme(&mut self) {
        let appearance = &self.config.appearance;
        let scheme = theme::resolve(appearance.mode, &appearance.schedule, self.now.time());
        if scheme != self.scheme {
            self.scheme = scheme;
            self.theme = iced_theme(scheme);
        }
    }

    /// Shows `panel`, or closes the open one for `Panel::None`. In session
    /// mode this also creates or removes the surface that holds the panel.
    fn open(&mut self, panel: Panel) -> Task<Message> {
        self.panel = panel;
        self.power_menu = false;
        self.query.clear();
        self.search_extras.clear();
        self.selected = 0;
        self.picked = None;
        self.password.clear();
        self.problem = None;
        self.page = QuickPage::Main;
        self.wifi_problem = None;
        self.picked_device = None;
        self.switch_selected = 0;
        let read = if panel == Panel::Quick {
            self.read_status()
        } else if matches!(panel, Panel::TaskView | Panel::Switcher) && self.session {
            background(read_thumbnails).map(Message::Thumbnails)
        } else {
            Task::none()
        };
        self.open_surface(panel).chain(read)
    }

    fn open_surface(&mut self, panel: Panel) -> Task<Message> {
        if !self.session {
            return self.focus_search();
        }
        match (panel, self.panel_surface) {
            (Panel::None, Some(surface)) => {
                self.panel_surface = None;
                window::close(surface)
            }
            (Panel::None, None) | (_, Some(_)) => self.focus_search(),
            (_, None) => {
                // The layer covers the screen above the taskbar: the panel is
                // drawn in a corner, and a click anywhere else closes it.
                let (id, open) = Message::layershell_open(NewLayerShellSettings {
                    layer: Layer::Overlay,
                    anchor: Anchor::all(),
                    exclusive_zone: None,
                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                    ..NewLayerShellSettings::default()
                });
                self.panel_surface = Some(id);
                open.chain(self.focus_search())
            }
        }
    }

    /// Reads the system state again, unless a read is already running.
    fn read_status(&mut self) -> Task<Message> {
        if self.reading_status {
            return Task::none();
        }
        self.reading_status = true;
        background(system::status).map(Message::StatusRead)
    }

    /// Runs a change to the system in the background. In preview mode
    /// nothing is changed, so the developer's own computer is left alone.
    fn apply(&mut self, change: impl FnOnce() -> Result<(), String> + Send + 'static) -> Task<Message> {
        self.problem = None;
        if !self.session {
            self.problem = Some("Preview: changes are not applied to this computer.".into());
            return Task::none();
        }
        self.busy = true;
        background(change).map(Message::Applied)
    }

    fn open_page(&mut self, page: QuickPage) -> Task<Message> {
        self.page = page;
        self.picked = None;
        self.password.clear();
        self.wifi_problem = None;
        self.picked_device = None;
        self.problem = None;
        self.reload_page()
    }

    fn picked_network(&self) -> Option<&WifiNetwork> {
        self.networks
            .iter()
            .find(|n| Some(&n.name) == self.picked.as_ref())
    }

    fn picked_network_mut(&mut self) -> Option<&mut WifiNetwork> {
        let picked = self.picked.clone();
        self.networks
            .iter_mut()
            .find(|n| Some(&n.name) == picked.as_ref())
    }

    /// Reads what the open page lists, in the background.
    fn reload_page(&mut self) -> Task<Message> {
        match self.page {
            QuickPage::Main => Task::none(),
            QuickPage::Wifi => background(system::wifi_networks).map(Message::NetworksRead),
            QuickPage::Bluetooth => {
                let read = background(system::bluetooth_devices).map(Message::BluetoothRead);
                if self.bluetooth_scanning || self.status.bluetooth != Some(true) {
                    return read;
                }
                self.bluetooth_scanning = true;
                let scan = background(|| {
                    let _ = system::bluetooth_scan();
                })
                .map(|()| Message::BluetoothScanned);
                Task::batch([read, scan])
            }
            QuickPage::Sound => background(system::sound_outputs).map(Message::SoundOutputsRead),
            QuickPage::Notifications => background(system::notifications).map(Message::NotificationsRead),
        }
    }

    fn notify(&mut self, notice: String) -> Task<Message> {
        self.notice = notice;
        self.open(Panel::Notice)
    }

    fn launch(&mut self, id: &str) -> Task<Message> {
        let Some(app) = self
            .apps
            .iter()
            .chain(&self.shortcuts)
            .chain(&self.search_extras)
            .find(|app| app.id == id)
        else {
            return Task::none();
        };
        match app.launch() {
            Ok(()) => self.open(Panel::None),
            Err(_) if self.sample_apps => self.notify(format!(
                "{} is a sample entry: no installed apps were found on this system.",
                app.name
            )),
            Err(problem) => self.notify(format!("Could not start {}: {problem}", app.name)),
        }
    }

    /// Picks up settings changed by another program (the Settings app).
    fn reload_config_if_changed(&mut self) {
        let Some(path) = self.config_path.clone() else {
            return;
        };
        let changed = modified(&path);
        if changed == self.config_changed {
            return;
        }
        self.config_changed = changed;
        if let Ok(config) = Config::load(&path) {
            self.config = config;
            self.refresh_scheme();
            self.refresh_wallpaper();
        }
    }

    /// Loads the wallpaper picture when the choice changed.
    fn refresh_wallpaper(&mut self) {
        let wanted = self.config.appearance.wallpaper.clone().filter(|p| p.is_file());
        let loaded = self.wallpaper_image.as_ref().map(|(path, _)| path);
        if wanted.as_ref() != loaded {
            self.wallpaper_image = wanted.map(|path| (path.clone(), image::Handle::from_path(path)));
        }
    }

    /// Reads the Desktop folder again (a few small reads).
    fn refresh_desktop(&mut self) {
        let items = self
            .desktop_dir
            .as_deref()
            .map(desktop::desktop_items)
            .unwrap_or_default();
        if items != self.desktop_items {
            self.desktop_items = items;
            self.desktop_selected = None;
        }
    }

    fn desktop_action(&mut self, action: DesktopAction) -> Task<Message> {
        self.desktop_menu = None;
        let dir = self.desktop_dir.clone();
        let dir_text = dir
            .as_ref()
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_default();
        let started = match action {
            DesktopAction::NewFolder => {
                let made = dir
                    .as_deref()
                    .ok_or_else(|| "There is no Desktop folder.".to_string());
                match made.and_then(desktop::new_folder) {
                    Ok(_) => {
                        self.refresh_desktop();
                        return Task::none();
                    }
                    Err(problem) => Err(problem),
                }
            }
            DesktopAction::Terminal => std::process::Command::new("foot")
                .arg(format!("--working-directory={dir_text}"))
                .spawn()
                .map(drop)
                .map_err(|e| e.to_string()),
            DesktopAction::OpenFolder => {
                if let Some(dir) = &dir {
                    let _ = std::fs::create_dir_all(dir);
                }
                std::process::Command::new("xdg-open")
                    .arg(&dir_text)
                    .spawn()
                    .map(drop)
                    .map_err(|e| e.to_string())
            }
            DesktopAction::Wallpaper => std::process::Command::new("horizon-settings")
                .arg("personalisation")
                .spawn()
                .map(drop)
                .map_err(|e| e.to_string()),
            DesktopAction::Settings => std::process::Command::new("horizon-settings")
                .spawn()
                .map(drop)
                .map_err(|e| e.to_string()),
        };
        match started {
            Ok(()) => Task::none(),
            Err(problem) => self.notify(format!("{}: {problem}", action.label())),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // The compositor switches; the file it writes tells us.
            Message::NextLayout => tell_compositor("next-layout".into()),
            Message::Comp(command) => tell_compositor(command),
            Message::Thumbnails(thumbnails) => self.thumbnails = thumbnails,
            Message::Tick => {
                self.keyboard = read_keyboard();
                self.desktops = read_desktops();
                self.recording = recording_file().is_some_and(|p| p.exists());
                self.now = Local::now();
                self.reload_config_if_changed();
                self.refresh_desktop();
                self.refresh_scheme();
            }
            Message::StatusChanged(status) => {
                if !self.reading_status {
                    return self.update(Message::StatusRead(status));
                }
            }
            Message::StatusRead(status) => {
                self.reading_status = false;
                if !self.adjusting {
                    if let Some(volume) = status.volume {
                        self.volume = volume.level * 100.0;
                    }
                    if let Some(brightness) = status.brightness {
                        self.brightness = brightness;
                    }
                }
                let wifi_turned_on = status.wifi == Some(true) && self.status.wifi != Some(true);
                let bluetooth_turned_on =
                    status.bluetooth == Some(true) && self.status.bluetooth != Some(true);
                self.status = status;
                if (self.page == QuickPage::Wifi && wifi_turned_on)
                    || (self.page == QuickPage::Bluetooth && bluetooth_turned_on)
                {
                    return self.reload_page();
                }
            }
            Message::NetworksRead(networks) => self.networks = networks,
            Message::Applied(result) => {
                self.busy = false;
                self.adjusting = false;
                if let Err(problem) = result {
                    self.problem = Some(problem);
                }
                let page = self.reload_page();
                // A read started before the change would show the old state.
                self.reading_status = false;
                return Task::batch([self.read_status(), page]);
            }
            Message::SetWifi(on) => {
                if let Some(wifi) = self.status.wifi.as_mut() {
                    *wifi = on;
                }
                return self.apply(move || system::set_wifi(on));
            }
            Message::SetBluetooth(on) => {
                if let Some(bluetooth) = self.status.bluetooth.as_mut() {
                    *bluetooth = on;
                }
                return self.apply(move || system::set_bluetooth(on));
            }
            Message::ToggleMute => {
                if let Some(volume) = self.status.volume.as_mut() {
                    volume.muted = !volume.muted;
                    let muted = volume.muted;
                    return self.apply(move || system::set_muted(muted));
                }
            }
            Message::Volume(level) => {
                self.adjusting = true;
                self.volume = level;
            }
            Message::VolumeReleased => {
                let level = self.volume / 100.0;
                return self.apply(move || system::set_volume(level));
            }
            Message::Brightness(percent) => {
                self.adjusting = true;
                self.brightness = percent;
            }
            Message::BrightnessReleased => {
                let percent = self.brightness;
                return self.apply(move || system::set_brightness(percent));
            }
            Message::OpenPage(page) => return self.open_page(page),
            // As on Windows: choosing a network shows its Connect (or
            // Disconnect) button; a password field appears when one is needed.
            Message::PickNetwork(name) => {
                if self.busy {
                    return Task::none();
                }
                self.picked = (self.picked.as_ref() != Some(&name)).then_some(name);
                self.password.clear();
                self.wifi_problem = None;
            }
            Message::Password(password) => {
                self.password = password;
                self.wifi_problem = None;
            }
            Message::Connect => {
                let network = self.picked_network().cloned();
                let Some(network) = network else {
                    return Task::none();
                };
                if self.busy || network.active {
                    return Task::none();
                }
                if network.security == Security::Enterprise {
                    self.wifi_problem =
                        Some("This network needs a company login, which is not supported yet.".into());
                    return Task::none();
                }
                let asks_password = needs_password(&network);
                if asks_password && self.password.is_empty() {
                    return operation::focus(PASSWORD_ID);
                }
                let password = asks_password.then(|| self.password.clone());
                self.wifi_problem = None;
                if !self.session {
                    self.wifi_problem = Some("Preview: changes are not applied to this computer.".into());
                    return Task::none();
                }
                self.busy = true;
                return background(move || system::connect_wifi(&network, password.as_deref()))
                    .map(Message::WifiJoined);
            }
            Message::WifiJoined(result) => {
                self.busy = false;
                match result {
                    Ok(()) => {
                        self.picked = None;
                        self.password.clear();
                    }
                    Err(problem) => {
                        let wrong = problem == system::WRONG_PASSWORD;
                        // The network is no longer saved: show the field again.
                        if let Some(network) = self.picked_network_mut() {
                            if wrong || !network.saved {
                                network.saved = false;
                            }
                        }
                        self.password.clear();
                        self.wifi_problem = Some(problem);
                        self.reading_status = false;
                        return Task::batch([self.read_status(), operation::focus(PASSWORD_ID)]);
                    }
                }
                self.reading_status = false;
                return Task::batch([self.read_status(), self.reload_page()]);
            }
            Message::WifiDisconnect(name) => {
                self.picked = None;
                return self.apply(move || system::disconnect_wifi(&name));
            }
            Message::WifiForget(name) => {
                self.picked = None;
                return self.apply(move || system::forget_wifi(&name));
            }
            Message::BluetoothRead(devices) => self.bluetooth_devices = devices,
            Message::BluetoothScanned => {
                self.bluetooth_scanning = false;
                if self.page == QuickPage::Bluetooth {
                    return background(system::bluetooth_devices).map(Message::BluetoothRead);
                }
            }
            Message::PickDevice(address) => {
                if !self.busy {
                    self.picked_device = (self.picked_device.as_ref() != Some(&address)).then_some(address);
                }
            }
            Message::BluetoothConnect(address) => {
                let Some(device) = self
                    .bluetooth_devices
                    .iter()
                    .find(|d| d.address == address)
                    .cloned()
                else {
                    return Task::none();
                };
                return self.apply(move || system::bluetooth_connect(&device));
            }
            Message::BluetoothDisconnect(address) => {
                return self.apply(move || system::bluetooth_disconnect(&address));
            }
            Message::BluetoothForget(address) => {
                self.picked_device = None;
                return self.apply(move || system::bluetooth_forget(&address));
            }
            Message::BluetoothMore => match std::process::Command::new("blueman-manager").spawn() {
                Ok(_) => return self.open(Panel::None),
                Err(problem) => self.problem = Some(format!("Could not open Bluetooth settings: {problem}")),
            },
            Message::SoundOutputsRead(outputs) => self.sound_outputs = outputs,
            Message::NotificationsRead(list) => self.notifications = list,
            Message::SetDoNotDisturb(on) => {
                if let Some(quiet) = self.status.do_not_disturb.as_mut() {
                    *quiet = on;
                }
                return self.apply(move || system::set_do_not_disturb(on));
            }
            Message::ClearNotifications(ids) => {
                self.notifications.retain(|n| !ids.contains(&n.id));
                return self.apply(move || system::clear_notifications(&ids));
            }
            Message::SetSoundOutput(id) => {
                for output in &mut self.sound_outputs {
                    output.default = output.id == id;
                }
                return self.apply(move || system::set_sound_output(id));
            }
            Message::TypeAhead(text) => {
                if self.panel != Panel::Start {
                    return Task::none();
                }
                self.query.push_str(&text);
                self.selected = 0;
                return Task::batch([
                    operation::focus(SEARCH_ID),
                    operation::move_cursor_to_end(SEARCH_ID),
                ]);
            }
            Message::WindowsChanged(windows) => {
                if let Some(active) = windows.iter().find(|w| w.active) {
                    self.recent.retain(|id| *id != active.id);
                    self.recent.insert(0, active.id);
                }
                self.recent.retain(|id| windows.iter().any(|w| w.id == *id));
                self.windows = windows;
                let count = self.switch_windows().len();
                if matches!(self.panel, Panel::TaskView | Panel::Switcher) {
                    if count == 0 {
                        return self.open(Panel::None);
                    }
                    self.switch_selected = self.switch_selected.min(count - 1);
                }
            }
            Message::MoveSideways(step) => {
                let count = self.switch_windows().len();
                if matches!(self.panel, Panel::TaskView | Panel::Switcher) && count > 0 {
                    self.switch_selected =
                        (self.switch_selected as isize + step).rem_euclid(count as isize) as usize;
                }
            }
            Message::AltReleased if self.panel != Panel::Switcher => {}
            Message::ChooseWindow | Message::AltReleased
                if matches!(self.panel, Panel::TaskView | Panel::Switcher) =>
            {
                let chosen = self.switch_windows().get(self.switch_selected).map(|w| w.id);
                let close = self.open(Panel::None);
                if let Some(id) = chosen {
                    windows::request(windows::Request::Activate(id));
                }
                return close;
            }
            Message::ChooseWindow | Message::AltReleased => {}
            Message::SwitchTo(id) => {
                let close = self.open(Panel::None);
                windows::request(windows::Request::Activate(id));
                return close;
            }
            Message::CloseWindow(id) => windows::request(windows::Request::Close(id)),
            Message::TaskbarClick(key) => return self.taskbar_click(&key),
            // The search field can only take focus once its surface exists.
            Message::SurfaceOpened(id) if self.panel_surface == Some(id) => return self.focus_search(),
            Message::SurfaceOpened(_) => {}
            Message::Scanned(catalog) => {
                self.scanning = false;
                match catalog {
                    Some(catalog) => self.set_catalog(&catalog),
                    // Nothing changed, but an empty cache still needs the samples.
                    None if self.apps.is_empty() => self.set_catalog(&Catalog::default()),
                    None => {}
                }
            }
            Message::Toggle(Panel::Notifications) => {
                if self.panel == Panel::Quick && self.page == QuickPage::Notifications {
                    return self.open(Panel::None);
                }
                let open = self.open(Panel::Quick);
                return open.chain(self.open_page(QuickPage::Notifications));
            }
            Message::Toggle(Panel::Switcher) => {
                // Alt+Tab again while the switcher is open: the next window.
                if matches!(self.panel, Panel::Switcher | Panel::TaskView) {
                    return self.update(Message::MoveSideways(1));
                }
                let count = self.switch_windows().len();
                if count == 0 {
                    return Task::none();
                }
                let open = self.open(Panel::Switcher);
                // The window used before this one, as on Windows.
                self.switch_selected = usize::from(count > 1);
                return open;
            }
            Message::Toggle(panel) => {
                let next = if self.panel == panel { Panel::None } else { panel };
                return self.open(next);
            }
            Message::ClosePanel => return self.open(Panel::None),
            Message::Query(query) => {
                self.query = query;
                self.selected = 0;
                self.update_search_extras();
            }
            Message::MoveSelection(step) => {
                let count = self.results().len();
                if self.searching() && count > 0 {
                    self.selected = (self.selected as isize + step).rem_euclid(count as isize) as usize;
                }
            }
            Message::LaunchSelected if !self.searching() => {}
            Message::LaunchSelected => {
                if let Some(id) = self.results().get(self.selected).map(|app| app.id.clone()) {
                    return self.launch(&id);
                }
            }
            Message::Launch(id) => return self.launch(&id),
            Message::Run(command) => {
                let started = std::process::Command::new(command[0]).args(&command[1..]).spawn();
                if let Err(problem) = started {
                    return self.notify(format!("Could not start {}: {problem}", command[0]));
                }
                return self.open(Panel::None);
            }
            Message::CycleMode => {
                self.config.appearance.mode = self.config.appearance.mode.next();
                self.refresh_scheme();
                if let Some(path) = &self.config_path {
                    if let Err(problem) = self.config.save(path) {
                        return self.notify(format!("Theme not saved: {problem}"));
                    }
                }
            }
            Message::ToggleGlass => {
                self.config.appearance.glass = !self.config.appearance.glass;
                if let Some(path) = &self.config_path {
                    if let Err(problem) = self.config.save(path) {
                        self.problem = Some(format!("Not saved: {problem}"));
                    }
                }
            }
            Message::TogglePowerMenu => self.power_menu = !self.power_menu,
            Message::DesktopClick => {
                self.desktop_selected = None;
                self.desktop_menu = None;
            }
            Message::DesktopSelect(index) => {
                self.desktop_selected = Some(index);
                self.desktop_menu = None;
            }
            Message::DesktopOpen(index) => {
                if let Some(item) = self.desktop_items.get(index) {
                    if let Err(problem) = desktop::open(item) {
                        return self.notify(problem);
                    }
                }
            }
            Message::DesktopMenu => self.desktop_menu = Some(pointer()),
            Message::DesktopAction(action) => return self.desktop_action(action),
            Message::Power(action) => {
                let started = std::process::Command::new("sh")
                    .args(["-c", action.command()])
                    .spawn();
                if let Err(problem) = started {
                    let words = action.label().to_lowercase();
                    return self.notify(format!("Could not {words}: {problem}"));
                }
                return self.open(Panel::None);
            }
            // Layer-shell requests added by `to_layer_message`: the runtime
            // acts on them before they could reach this function.
            _ => {}
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let windows = if self.session {
            Subscription::run(window_list)
        } else {
            Subscription::none()
        };
        Subscription::batch([
            windows,
            Subscription::run(toggle_requests),
            window::open_events().map(Message::SurfaceOpened),
            // Not a plain one-second timer: every message redraws every
            // surface of the shell, and the compositor then redraws the
            // whole screen. The watcher only speaks when something changed.
            Subscription::run(watch_changes),
            // Not `keyboard::listen`: that skips keys a focused widget has
            // used, and the search field uses Escape to drop its focus.
            iced::event::listen_with(|event, status, _window| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key, modifiers, text, ..
                }) => shortcut(&key, modifiers).or_else(|| {
                    // Typing that no field took: the search field takes it.
                    let plain = !(modifiers.control() || modifiers.alt() || modifiers.logo());
                    let text = text.filter(|t| plain && !t.chars().any(char::is_control))?;
                    (status == iced::event::Status::Ignored).then(|| Message::TypeAhead(text.to_string()))
                }),
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    remember_pointer(position);
                    None
                }
                iced::Event::Keyboard(keyboard::Event::KeyReleased {
                    key: Key::Named(Named::Alt),
                    ..
                }) => Some(Message::AltReleased),
                iced::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) if !modifiers.alt() => {
                    Some(Message::AltReleased)
                }
                _ => None,
            }),
        ])
    }
}

/// True when joining `network` needs a password typed in.
pub fn needs_password(network: &WifiNetwork) -> bool {
    !network.saved && network.security == Security::Password
}

/// True when the compositor blurs what is behind the shell's glass
/// (horizon-comp sets `HORIZON_FROSTED=1` for the programs it starts).
fn frosted() -> bool {
    std::env::var("HORIZON_FROSTED").as_deref() == Ok("1")
        || std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| std::path::Path::new(&dir).join("horizon-frosted").exists())
}

/// Runs `work` on its own thread, so slow system tools never freeze the
/// shell, and delivers its result as a task.
fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Task<T> {
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    Task::future(async move { receiver.await.ok() }).and_then(Task::done)
}

/// The open windows, from the window manager (session mode only).
fn window_list() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::{SinkExt, StreamExt};

    iced::stream::channel(8, async |mut output| {
        let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            if let Err(problem) = windows::follow(|list| sender.unbounded_send(list).is_ok()) {
                eprintln!("horizon-shell: open windows will not show in the taskbar: {problem}");
            }
        });
        while let Some(list) = receiver.next().await {
            if output.send(Message::WindowsChanged(list)).await.is_err() {
                break;
            }
        }
    })
}

/// Panel toggles requested by `horizon-shell --toggle`, e.g. from the
/// compositor's Windows-key binding.
fn toggle_requests() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::{SinkExt, StreamExt};

    iced::stream::channel(8, async |mut output| {
        let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            if let Err(problem) = ipc::listen(|request| sender.unbounded_send(request).is_ok()) {
                eprintln!("horizon-shell: the Windows key will not work: {problem}");
            }
        });
        while let Some(request) = receiver.next().await {
            let message = match request {
                ipc::Request::Toggle(panel) => Message::Toggle(panel),
                ipc::Request::Choose => Message::AltReleased,
            };
            if output.send(message).await.is_err() {
                break;
            }
        }
    })
}

/// When the file at `path` was last changed.
fn modified(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Global keys. Ctrl+Space also opens the Start menu because, in preview mode,
/// the host desktop usually keeps the Super key for itself.
fn shortcut(key: &Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    match key.as_ref() {
        Key::Named(Named::Super) => Some(Message::Toggle(Panel::Start)),
        Key::Named(Named::Space) if modifiers.control() => Some(Message::Toggle(Panel::Start)),
        Key::Named(Named::Escape) => Some(Message::ClosePanel),
        Key::Named(Named::ArrowDown) => Some(Message::MoveSelection(1)),
        Key::Named(Named::ArrowRight) => Some(Message::MoveSideways(1)),
        Key::Named(Named::ArrowLeft) => Some(Message::MoveSideways(-1)),
        Key::Named(Named::Tab) if modifiers.shift() => Some(Message::MoveSideways(-1)),
        Key::Named(Named::Tab) => Some(Message::MoveSideways(1)),
        Key::Named(Named::Enter) => Some(Message::ChooseWindow),
        Key::Named(Named::ArrowUp) => Some(Message::MoveSelection(-1)),
        _ => None,
    }
}

/// Checks, on a background thread, whether the cached catalog is still
/// right, and rescans and re-saves it if not.
fn refresh_catalog(cached: Option<Catalog>, cache_path: Option<PathBuf>) -> Task<Message> {
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let data_dirs = apps::data_dirs();
        let fresh = cached.is_some_and(|catalog| catalog.is_fresh(&data_dirs));
        let scanned = (!fresh).then(|| {
            let catalog = Catalog::scan(&data_dirs);
            if let Some(path) = cache_path {
                // A cache that cannot be written only costs speed next time.
                let _ = catalog.save(&path);
            }
            catalog
        });
        let _ = sender.send(scanned);
    });
    Task::perform(receiver, |scanned| Message::Scanned(scanned.ok().flatten()))
}

fn iced_theme(scheme: Scheme) -> Theme {
    let p = scheme.palette();
    let (name, base) = match scheme {
        Scheme::Light => ("Horizon Light", Theme::Light),
        Scheme::Dark => ("Horizon Dark", Theme::Dark),
    };
    Theme::custom(
        name,
        iced::theme::Palette {
            background: style::color(p.background),
            text: style::color(p.text),
            primary: style::color(p.accent),
            danger: style::color(p.danger),
            ..base.palette()
        },
    )
}

/// Stand-in apps, shown only when the system has no `.desktop` files at all
/// (for example in a bare container), so the shell still has something to show.
fn sample_apps_catalog() -> Vec<App> {
    [
        ("horizon-files", "Files", "Browse your folders and drives"),
        ("firefox", "Firefox", "Browse the web"),
        ("horizon-terminal", "Terminal", "Run commands"),
        (
            "horizon-settings",
            "Settings",
            "Change how HorizonOS looks and works",
        ),
        ("horizon-text", "Text Editor", "Write and edit text files"),
        ("horizon-photos", "Photos", "View and organise pictures"),
        ("horizon-music", "Music", "Play your music library"),
        ("horizon-calendar", "Calendar", "Plan your days"),
        ("horizon-store", "Software", "Install and update apps"),
    ]
    .into_iter()
    .map(|(id, name, summary)| App {
        id: id.to_string(),
        name: name.to_string(),
        summary: summary.to_string(),
        exec: id.to_string(),
        ..App::default()
    })
    .collect()
}

/// Where the pointer last was, for where the desktop menu opens. Kept here,
/// not in a message: a message per pointer move would redraw the shell
/// (and the whole screen) for every move.
static POINTER: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((0.0, 0.0));

fn remember_pointer(at: iced::Point) {
    if let Ok(mut pointer) = POINTER.lock() {
        *pointer = (at.x, at.y);
    }
}

fn pointer() -> iced::Point {
    let (x, y) = POINTER.lock().map(|p| *p).unwrap_or_default();
    iced::Point::new(x, y)
}

/// `$XDG_RUNTIME_DIR/horizon-keyboard`, written by horizon-comp: the
/// keyboard language in use, and how many the user has.
fn keyboard_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("horizon-keyboard"))
}

/// Sends one command to horizon-comp's control socket, off this thread.
fn tell_compositor(command: String) {
    std::thread::spawn(move || {
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
            use std::io::Write;
            let path = PathBuf::from(dir).join("horizon-comp.sock");
            if let Ok(mut stream) = std::os::unix::net::UnixStream::connect(path) {
                let _ = writeln!(stream, "{command}");
            }
        }
    });
}

/// `$XDG_RUNTIME_DIR/horizon-desktops`, written by horizon-comp: the
/// current virtual desktop's number, then one name per line.
fn desktops_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("horizon-desktops"))
}

/// Asks horizon-comp to draw the open windows small, and loads the
/// pictures. Waits at most two seconds.
fn read_thumbnails() -> std::collections::HashMap<u32, iced::widget::image::Handle> {
    use std::io::{BufRead, Write};
    let mut found = std::collections::HashMap::new();
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
        return found;
    };
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(dir.join("horizon-comp.sock")) else {
        return found;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    if writeln!(stream, "thumbnails").is_err() {
        return found;
    }
    let mut answer = String::new();
    let _ = std::io::BufReader::new(&stream).read_line(&mut answer);
    if !answer.starts_with("ok") {
        return found;
    }
    let Ok(entries) = std::fs::read_dir(dir.join("horizon-thumbs")) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse().ok());
        if let (Some(id), Ok(bytes)) = (id, std::fs::read(&path)) {
            found.insert(id, iced::widget::image::Handle::from_bytes(bytes));
        }
    }
    found
}

/// Present while horizon-comp records the screen.
fn recording_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("horizon-recording"))
}

fn read_desktops() -> (usize, Vec<String>) {
    let text = desktops_file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    let mut lines = text.lines();
    let current = lines.next().and_then(|n| n.trim().parse().ok()).unwrap_or(0);
    let names: Vec<String> = lines.map(str::to_string).collect();
    (current, names)
}

fn read_keyboard() -> (String, usize) {
    let text = keyboard_file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    let mut lines = text.lines();
    let id = lines.next().unwrap_or("us").trim().to_string();
    let count = lines.next().and_then(|n| n.trim().parse().ok()).unwrap_or(1);
    (id, count)
}

/// How often the watcher looks for changes.
const WATCH_EVERY: Duration = Duration::from_secs(1);
/// How often it reads the network, sound and battery state, in watch steps.
const STATUS_STEPS: u32 = 15;

/// Sends `Tick` only when something the shell shows may have changed: the
/// clock's minute, the settings file, the Desktop folder or the keyboard
/// language; and
/// `StatusChanged` when the system state differs from the last reading.
fn watch_changes() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::{SinkExt, StreamExt};

    iced::stream::channel(8, async |mut output| {
        let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            let config = Config::default_path();
            let desktop = desktop::desktop_dir();
            let keyboard = keyboard_file();
            let desktops = desktops_file();
            let recording = recording_file();
            let stamp = || {
                (
                    Local::now().format("%Y-%m-%d %H:%M").to_string(),
                    config.as_deref().and_then(modified),
                    desktop.as_deref().and_then(modified),
                    keyboard.as_deref().and_then(modified),
                    desktops.as_deref().and_then(modified),
                    recording.as_deref().is_some_and(|p| p.exists()),
                )
            };
            let mut last = stamp();
            let mut last_status: Option<Status> = None;
            let mut step = 0;
            loop {
                std::thread::sleep(WATCH_EVERY);
                let now = stamp();
                if now != last {
                    last = now;
                    if sender.unbounded_send(Message::Tick).is_err() {
                        return;
                    }
                }
                step += 1;
                if step >= STATUS_STEPS {
                    step = 0;
                    let status = system::status();
                    if last_status.as_ref() != Some(&status) {
                        last_status = Some(status.clone());
                        if sender.unbounded_send(Message::StatusChanged(status)).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        while let Some(message) = receiver.next().await {
            if output.send(message).await.is_err() {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<Options>, String> {
        Options::parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn options_parse() {
        assert_eq!(parse(&[]), Ok(Some(Options::default())));
        assert_eq!(parse(&["--help"]), Ok(None));
        assert_eq!(
            parse(&["--mode", "dark", "--open", "quick"]),
            Ok(Some(Options {
                session: false,
                toggle: None,
                mode: Some(Mode::Dark),
                open: Panel::Quick,
                search: String::new(),
            }))
        );
        assert!(parse(&["--session"]).unwrap().unwrap().session);
        assert_eq!(
            parse(&["--toggle", "start"]).unwrap().unwrap().toggle,
            Some(Panel::Start)
        );
        assert!(parse(&["--toggle", "nothing"]).is_err());
        assert!(parse(&["--mode"]).is_err());
        assert!(parse(&["--mode", "pink"]).is_err());
        assert!(parse(&["--wat"]).is_err());
    }

    #[test]
    fn power_verbs() {
        assert_eq!(Power::ShutDown.command(), "systemctl poweroff");
        assert_eq!(Power::Restart.command(), "systemctl reboot");
        assert!(Power::Sleep.command().starts_with("horizon-lock"));
    }

    #[test]
    fn shortcuts() {
        let none = keyboard::Modifiers::default();
        assert!(matches!(
            shortcut(&Key::Named(Named::Super), none),
            Some(Message::Toggle(Panel::Start))
        ));
        assert!(shortcut(&Key::Named(Named::Space), none).is_none());
        assert!(matches!(
            shortcut(&Key::Named(Named::Space), keyboard::Modifiers::CTRL),
            Some(Message::Toggle(Panel::Start))
        ));
    }
}
