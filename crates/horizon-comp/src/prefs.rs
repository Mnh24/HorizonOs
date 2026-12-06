//! The parts of the HorizonOS settings the compositor applies itself:
//! keyboard languages, mouse and touchpad, and turning the screen off and
//! sleeping when nobody uses the computer.
//!
//! The settings file is checked every few seconds, so a change made in
//! Settings takes effect at once, without signing out.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs};

use horizon_core::config::{Config, Mouse, KEYBOARD_SWITCH_OPTIONS};
use smithay::input::keyboard::XkbConfig;
use smithay::reexports::input::{AccelProfile, Device, DeviceCapability};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::Resource;
use smithay::wayland::idle_inhibit::IdleInhibitHandler;

use crate::state::Horizon;

/// How often the settings file and the idle time are checked.
pub const CHECK_EVERY: Duration = Duration::from_secs(5);

/// The lock screen turns the screen off sooner, as on Windows.
const LOCKED_SCREEN_OFF: Duration = Duration::from_secs(60);

pub struct Prefs {
    path: Option<PathBuf>,
    modified: Option<SystemTime>,
    pub config: Config,
    /// Mice and touchpads, to apply mouse settings to when they change.
    pub devices: Vec<Device>,
    /// The last key press, click or pointer move.
    pub last_input: Instant,
    /// The screens were turned off for being idle.
    pub screens_off: bool,
    /// The computer was put to sleep for being idle (not again until used).
    slept: bool,
    /// Surfaces that keep the screen on, e.g. a playing video.
    inhibitors: Vec<WlSurface>,
    /// The keyboard language last written for the taskbar.
    layout: String,
    /// The wall-clock time of the last check: a big jump means the
    /// computer slept (the monotonic clock stops while it sleeps).
    last_check: SystemTime,
}

/// What the hardware should do after [`Horizon::idle_check`].
#[derive(Debug, PartialEq, Eq)]
pub enum Idle {
    Nothing,
    TurnScreensOff,
    /// The computer woke from sleep: show the screens (the lid was opened,
    /// so no key may have been pressed).
    TurnScreensOn,
}

impl Prefs {
    pub fn load() -> Self {
        let mut prefs = Self {
            path: Config::default_path(),
            modified: None,
            config: Config::default(),
            devices: Vec::new(),
            last_input: Instant::now(),
            screens_off: false,
            slept: false,
            inhibitors: Vec::new(),
            layout: String::new(),
            last_check: SystemTime::now(),
        };
        prefs.reread();
        prefs
    }

    /// Reads the settings file again if it changed. True if it did.
    fn reread(&mut self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        let modified = fs::metadata(path).and_then(|m| m.modified()).ok();
        if modified == self.modified {
            return false;
        }
        self.modified = modified;
        match Config::load(path) {
            Ok(config) => {
                let changed = config != self.config;
                self.config = config;
                changed
            }
            // Half-written or broken: keep what we have.
            Err(problem) => {
                eprintln!("horizon-comp: settings: {problem}");
                false
            }
        }
    }
}

impl Horizon {
    /// Applies the settings: at start, and whenever the file changes.
    pub fn apply_prefs(&mut self) {
        self.apply_keyboard();
        let mouse = self.prefs.config.mouse.clone();
        for device in &mut self.prefs.devices {
            set_up_pointer(device, &mouse);
        }
    }

    fn apply_keyboard(&mut self) {
        let (layout, variant) = self.prefs.config.keyboard.xkb_names();
        let keyboard = self.keyboard();
        let config = XkbConfig {
            rules: "",
            model: "",
            layout: &layout,
            variant: &variant,
            options: Some(KEYBOARD_SWITCH_OPTIONS.into()),
        };
        if keyboard.set_xkb_config(self, config).is_err() {
            eprintln!(
                "horizon-comp: keyboard languages {layout} ({variant}) could not be loaded; using English"
            );
            let english = XkbConfig {
                layout: "us",
                ..Default::default()
            };
            let _ = keyboard.set_xkb_config(self, english);
        }
        self.prefs.layout.clear();
        self.layout_changed();
    }

    /// Applies the settings again if the file changed.
    pub fn check_prefs(&mut self) {
        if self.prefs.reread() {
            self.apply_prefs();
        }
    }

    /// A new mouse, touchpad or keyboard was plugged in.
    pub fn device_added(&mut self, mut device: Device) {
        if device.has_capability(DeviceCapability::Pointer) {
            set_up_pointer(&mut device, &self.prefs.config.mouse);
            self.prefs.devices.push(device);
        }
    }

    pub fn device_removed(&mut self, device: &Device) {
        self.prefs.devices.retain(|d| d != device);
    }

    /// Tells the taskbar the keyboard language, when it changed. The
    /// taskbar reads `$XDG_RUNTIME_DIR/horizon-keyboard`.
    pub fn layout_changed(&mut self) {
        let keyboard = self.keyboard();
        let index = keyboard.with_xkb_state(self, |context| context.xkb().lock().unwrap().active_layout().0);
        let layouts = &self.prefs.config.keyboard.layouts;
        let id = layouts
            .get(index as usize)
            .or(layouts.first())
            .map_or("us", |s| s.as_str());
        if id == self.prefs.layout {
            return;
        }
        self.prefs.layout = id.to_string();
        if let Some(dir) = env::var_os("XDG_RUNTIME_DIR") {
            let text = format!("{id}\n{}\n", layouts.len());
            let _ = horizon_core::write_atomic(&PathBuf::from(dir).join("horizon-keyboard"), &text);
        }
    }

    /// The taskbar's language button: switch to the next language.
    pub fn next_layout(&mut self) {
        let keyboard = self.keyboard();
        keyboard.with_xkb_state(self, |mut context| context.cycle_next_layout());
        self.layout_changed();
    }

    /// Any key, click or pointer move. True if the screens are off and
    /// must be turned on again.
    pub fn user_active(&mut self) -> bool {
        self.prefs.last_input = Instant::now();
        self.prefs.slept = false;
        self.prefs.screens_off
    }

    /// Every few seconds: apply changed settings, and turn the screen off
    /// or sleep when nobody has used the computer for long enough.
    pub fn idle_check(&mut self) -> Idle {
        self.check_prefs();
        let now = SystemTime::now();
        let gap = now.duration_since(self.prefs.last_check).unwrap_or_default();
        self.prefs.last_check = now;
        if gap > CHECK_EVERY * 6 {
            self.prefs.last_input = Instant::now();
            self.prefs.slept = false;
            return Idle::TurnScreensOn;
        }
        self.prefs.inhibitors.retain(|surface| surface.is_alive());
        if !self.prefs.inhibitors.is_empty() {
            // A video is playing.
            self.prefs.last_input = Instant::now();
            return Idle::Nothing;
        }
        let idle = self.prefs.last_input.elapsed();
        let power = &self.prefs.config.power;
        let sleep_minutes = if on_battery() {
            power.sleep_on_battery_minutes
        } else {
            power.sleep_plugged_in_minutes
        };
        if sleep_minutes > 0 && !self.prefs.slept && idle >= minutes(sleep_minutes) {
            self.prefs.slept = true;
            eprintln!("horizon-comp: not used for {sleep_minutes} minutes: sleeping");
            // horizon-lock --on-sleep locks the screen first.
            crate::spawn("systemctl suspend");
            return Idle::Nothing;
        }
        let mut screen_off = (power.screen_off_minutes > 0).then(|| minutes(power.screen_off_minutes));
        if self.lock.locked {
            screen_off = Some(screen_off.map_or(LOCKED_SCREEN_OFF, |d| d.min(LOCKED_SCREEN_OFF)));
        }
        if !self.prefs.screens_off && screen_off.is_some_and(|after| idle >= after) {
            self.prefs.screens_off = true;
            // Settings > Privacy & security: ask for the password when the
            // computer is used again, as Windows does.
            if self.prefs.config.security.lock_when_screen_off
                && !self.lock.locked
                && !self.lock.has_program()
            {
                crate::spawn("horizon-lock");
            }
            return Idle::TurnScreensOff;
        }
        Idle::Nothing
    }
}

impl IdleInhibitHandler for Horizon {
    fn inhibit(&mut self, surface: WlSurface) {
        if !self.prefs.inhibitors.contains(&surface) {
            self.prefs.inhibitors.push(surface);
        }
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.prefs.inhibitors.retain(|s| *s != surface);
    }
}

smithay::delegate_idle_inhibit!(Horizon);

fn minutes(n: u32) -> Duration {
    Duration::from_secs(u64::from(n) * 60)
}

/// A laptop running on its battery (not plugged in).
fn on_battery() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    entries.flatten().any(|entry| {
        let read = |name: &str| fs::read_to_string(entry.path().join(name)).unwrap_or_default();
        read("type").trim() == "Battery" && read("status").trim() == "Discharging"
    })
}

/// Mouse and touchpad settings. Touchpads also ignore the palm while
/// typing, as on Windows.
fn set_up_pointer(device: &mut Device, mouse: &Mouse) {
    if device.config_accel_is_available() {
        let _ = device.config_accel_set_speed(mouse.speed.clamp(-1.0, 1.0));
        let _ = device.config_accel_set_profile(AccelProfile::Adaptive);
    }
    if device.config_left_handed_is_available() {
        let _ = device.config_left_handed_set(mouse.left_handed);
    }
    let touchpad = device.config_tap_finger_count() > 0;
    if touchpad {
        let _ = device.config_tap_set_enabled(mouse.tap_to_click);
        let _ = device.config_tap_set_drag_enabled(true);
        if device.config_dwt_is_available() {
            let _ = device.config_dwt_set_enabled(true);
        }
    }
    // A mouse wheel always scrolls the usual way; only the touchpad follows
    // the "natural" setting.
    if device.config_scroll_has_natural_scroll() {
        let _ = device.config_scroll_set_natural_scroll_enabled(touchpad && mouse.natural_scroll);
    }
}
