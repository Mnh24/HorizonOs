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

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Local};
use horizon_core::apps::{self, App};
use horizon_core::catalog::Catalog;
use horizon_core::config::Config;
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
}

/// Ways to end the session from the Start menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Power {
    ShutDown,
    Restart,
}

impl Power {
    /// The `systemctl` verb. The login service lets the person at the
    /// computer do this without a password.
    fn verb(self) -> &'static str {
        match self {
            Power::ShutDown => "poweroff",
            Power::Restart => "reboot",
        }
    }
}

/// Quick-settings switches that are not connected to system services yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Switch {
    Wifi,
    Bluetooth,
    DoNotDisturb,
}

/// An app's own icon, loaded from the icon directories.
enum AppIcon {
    Vector(svg::Handle),
    Raster(image::Handle),
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Tick,
    /// Session mode: a surface is ready to be drawn on and take input.
    SurfaceOpened(window::Id),
    /// The background scan finished. `None` means the cache was up to date.
    Scanned(Option<Catalog>),
    Toggle(Panel),
    ClosePanel,
    Query(String),
    MoveSelection(isize),
    LaunchSelected,
    Launch(String),
    CycleMode,
    Power(Power),
    Flip(Switch),
    Volume(f32),
    Brightness(f32),
}

struct Shell {
    config: Config,
    /// Where `config` is saved. `None` when the mode came from `--mode`, so a
    /// one-off run never overwrites the user's choice.
    config_path: Option<PathBuf>,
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
    wifi: bool,
    bluetooth: bool,
    do_not_disturb: bool,
    volume: f32,
    brightness: f32,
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
            wifi: true,
            bluetooth: false,
            do_not_disturb: false,
            volume: 60.0,
            brightness: 80.0,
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
        let task = Task::batch([
            wallpaper,
            shell.open(first_panel),
            refresh_catalog(cached, cache_path),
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
        self.scheme.palette()
    }

    fn results(&self) -> Vec<&App> {
        apps::search(&self.apps, &self.query)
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
        self.query.clear();
        self.selected = 0;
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

    fn notify(&mut self, notice: String) -> Task<Message> {
        self.notice = notice;
        self.open(Panel::Notice)
    }

    fn launch(&mut self, id: &str) -> Task<Message> {
        let Some(app) = self.apps.iter().find(|app| app.id == id) else {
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

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.now = Local::now();
                self.refresh_scheme();
            }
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
            Message::Toggle(panel) => {
                let next = if self.panel == panel { Panel::None } else { panel };
                return self.open(next);
            }
            Message::ClosePanel => return self.open(Panel::None),
            Message::Query(query) => {
                self.query = query;
                self.selected = 0;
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
            Message::CycleMode => {
                self.config.appearance.mode = self.config.appearance.mode.next();
                self.refresh_scheme();
                if let Some(path) = &self.config_path {
                    if let Err(problem) = self.config.save(path) {
                        return self.notify(format!("Theme not saved: {problem}"));
                    }
                }
            }
            Message::Power(action) => {
                let started = std::process::Command::new("systemctl").arg(action.verb()).spawn();
                if let Err(problem) = started {
                    return self.notify(format!("Could not {}: {problem}", action.verb()));
                }
            }
            Message::Flip(switch) => {
                let value = match switch {
                    Switch::Wifi => &mut self.wifi,
                    Switch::Bluetooth => &mut self.bluetooth,
                    Switch::DoNotDisturb => &mut self.do_not_disturb,
                };
                *value = !*value;
            }
            Message::Volume(volume) => self.volume = volume,
            Message::Brightness(brightness) => self.brightness = brightness,
            // Layer-shell requests added by `to_layer_message`: the runtime
            // acts on them before they could reach this function.
            _ => {}
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(toggle_requests),
            window::open_events().map(Message::SurfaceOpened),
            iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick),
            // Not `keyboard::listen`: that skips keys a focused widget has
            // used, and the search field uses Escape to drop its focus.
            iced::event::listen_with(|event, _status, _window| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    shortcut(&key, modifiers)
                }
                _ => None,
            }),
        ])
    }
}

/// Panel toggles requested by `horizon-shell --toggle`, e.g. from the
/// compositor's Windows-key binding.
fn toggle_requests() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::{SinkExt, StreamExt};

    iced::stream::channel(8, async |mut output| {
        let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            if let Err(problem) = ipc::listen(|panel| sender.unbounded_send(panel).is_ok()) {
                eprintln!("horizon-shell: the Windows key will not work: {problem}");
            }
        });
        while let Some(panel) = receiver.next().await {
            if output.send(Message::Toggle(panel)).await.is_err() {
                break;
            }
        }
    })
}

/// Global keys. Ctrl+Space also opens the Start menu because, in preview mode,
/// the host desktop usually keeps the Super key for itself.
fn shortcut(key: &Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    match key.as_ref() {
        Key::Named(Named::Super) => Some(Message::Toggle(Panel::Start)),
        Key::Named(Named::Space) if modifiers.control() => Some(Message::Toggle(Panel::Start)),
        Key::Named(Named::Escape) => Some(Message::ClosePanel),
        Key::Named(Named::ArrowDown) => Some(Message::MoveSelection(1)),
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
                open: Panel::Quick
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
        assert_eq!(Power::ShutDown.verb(), "poweroff");
        assert_eq!(Power::Restart.verb(), "reboot");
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
