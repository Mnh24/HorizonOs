//! Keyboard and mouse: pass events to the right program, and handle the
//! keys that belong to the desktop rather than to an app.

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent, GestureEndEvent,
    GesturePinchUpdateEvent, GestureSwipeUpdateEvent, InputBackend, InputEvent, KeyState, KeyboardKeyEvent,
    PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use smithay::input::keyboard::{FilterResult, Keysym};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::state::Horizon;
use crate::windows::{Side, Zone};

/// Keys the desktop handles itself, as on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// The Windows key on its own: open or close the Start menu.
    Start,
    /// Alt+F4: close the active window.
    Close,
    /// Alt+Tab without the shell: switch to the next window.
    NextWindow,
    /// Alt+Tab: the shell's window switcher.
    Switch,
    /// Ctrl+Alt+Backspace: leave the desktop.
    Quit,
    /// Win+Left and Win+Right: fill half the screen.
    Snap(Side),
    /// Win+Up: maximise or restore.
    Maximize,
    /// Win+Down: minimise.
    Minimize,
    /// Win+E, Win+T, Ctrl+Shift+Esc or Ctrl+Alt+Delete: open Files, a terminal, the task manager.
    Run(&'static str),
    /// Print Screen: save a screenshot in Pictures/Screenshots.
    Screenshot,
    /// Win+Alt+R: start or stop recording the screen.
    Record,
    /// Ctrl+Alt+F1 to F12: switch to that text console (on real hardware).
    Console(i32),
    /// Win+L: lock the computer.
    Lock,
    /// Win+D: show the desktop, or bring the windows back.
    ShowDesktop,
    /// Win+Ctrl+D, Win+Ctrl+Left and Right, Win+Ctrl+F4: virtual desktops.
    NewDesktop,
    NextDesktop(bool),
    CloseDesktop,
    /// Win+Ctrl+Shift+Left and Right: take the window to the desktop beside.
    MoveToDesktop(bool),
}

impl Horizon {
    pub fn process_input<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event } => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);
                let pressed = event.state() == KeyState::Pressed;
                let keyboard = self.keyboard();
                let shortcut = keyboard.input::<Shortcut, _>(
                    self,
                    event.key_code(),
                    event.state(),
                    serial,
                    time,
                    |state, modifiers, key| {
                        let sym = key.modified_sym();
                        if state.lock.locked {
                            return state.locked_key(modifiers, sym, pressed);
                        }
                        let is_super = matches!(sym, Keysym::Super_L | Keysym::Super_R);
                        if is_super {
                            if pressed {
                                state.super_alone = true;
                            } else if state.super_alone {
                                state.super_alone = false;
                                return FilterResult::Intercept(Shortcut::Start);
                            }
                            return FilterResult::Forward;
                        }
                        if !pressed && state.switching && !modifiers.alt {
                            state.switching = false;
                            ask_shell("choose");
                        }
                        if pressed {
                            state.super_alone = false;
                            let ctrl_alt = modifiers.ctrl && modifiers.alt;
                            if ctrl_alt {
                                let raw = sym.raw();
                                if (Keysym::XF86_Switch_VT_1.raw()..=Keysym::XF86_Switch_VT_12.raw())
                                    .contains(&raw)
                                {
                                    let console = (raw - Keysym::XF86_Switch_VT_1.raw() + 1) as i32;
                                    return FilterResult::Intercept(Shortcut::Console(console));
                                }
                            }
                            if modifiers.logo && modifiers.alt && matches!(sym, Keysym::r | Keysym::R) {
                                return FilterResult::Intercept(Shortcut::Record);
                            }
                            if modifiers.logo && modifiers.ctrl {
                                let shortcut = match sym {
                                    Keysym::Left if modifiers.shift => Some(Shortcut::MoveToDesktop(false)),
                                    Keysym::Right if modifiers.shift => Some(Shortcut::MoveToDesktop(true)),
                                    Keysym::Left => Some(Shortcut::NextDesktop(false)),
                                    Keysym::Right => Some(Shortcut::NextDesktop(true)),
                                    Keysym::d | Keysym::D => Some(Shortcut::NewDesktop),
                                    Keysym::F4 => Some(Shortcut::CloseDesktop),
                                    _ => None,
                                };
                                if let Some(shortcut) = shortcut {
                                    return FilterResult::Intercept(shortcut);
                                }
                            }
                            if modifiers.logo {
                                let shortcut = match sym {
                                    Keysym::Left => Some(Shortcut::Snap(Side::Left)),
                                    Keysym::Right => Some(Shortcut::Snap(Side::Right)),
                                    Keysym::Up => Some(Shortcut::Maximize),
                                    Keysym::Down => Some(Shortcut::Minimize),
                                    Keysym::e | Keysym::E => Some(Shortcut::Run("thunar")),
                                    Keysym::t | Keysym::T => Some(Shortcut::Run("foot")),
                                    Keysym::l | Keysym::L => Some(Shortcut::Lock),
                                    Keysym::d | Keysym::D => Some(Shortcut::ShowDesktop),
                                    Keysym::i | Keysym::I => Some(Shortcut::Run("horizon-settings")),
                                    Keysym::a | Keysym::A => {
                                        Some(Shortcut::Run("horizon-shell --toggle quick"))
                                    }
                                    Keysym::s => Some(Shortcut::Start),
                                    Keysym::n | Keysym::N => {
                                        Some(Shortcut::Run("horizon-shell --toggle notifications"))
                                    }
                                    Keysym::v | Keysym::V => Some(Shortcut::Run("horizon-clipboard")),
                                    Keysym::Tab => Some(Shortcut::Run("horizon-shell --toggle taskview")),
                                    Keysym::period | Keysym::semicolon => {
                                        Some(Shortcut::Run("horizon-clipboard emoji"))
                                    }
                                    _ => None,
                                };
                                if let Some(shortcut) = shortcut {
                                    return FilterResult::Intercept(shortcut);
                                }
                            }
                            if (modifiers.ctrl && modifiers.shift && sym == Keysym::Escape)
                                || (modifiers.ctrl && modifiers.alt && sym == Keysym::Delete)
                            {
                                return FilterResult::Intercept(Shortcut::Run("xfce4-taskmanager"));
                            }
                            if sym == Keysym::Print {
                                return FilterResult::Intercept(Shortcut::Screenshot);
                            }
                            if let Some(command) = special_key(sym) {
                                return FilterResult::Intercept(Shortcut::Run(command));
                            }
                            if modifiers.alt && sym == Keysym::F4 {
                                return FilterResult::Intercept(Shortcut::Close);
                            }
                            if modifiers.alt && sym == Keysym::Tab {
                                return FilterResult::Intercept(Shortcut::Switch);
                            }
                            if modifiers.ctrl && modifiers.alt && sym == Keysym::BackSpace {
                                return FilterResult::Intercept(Shortcut::Quit);
                            }
                        }
                        FilterResult::Forward
                    },
                );
                // Alt+Shift or Win+Space may have switched the language.
                self.layout_changed();
                if let Some(shortcut) = shortcut {
                    self.shortcut(shortcut);
                }
            }
            InputEvent::PointerMotion { event } => {
                let pointer = self.seat.get_pointer().expect("a pointer is added at start");
                let position = self.clamp_to_screens(pointer.current_location() + event.delta());
                let under = self.surface_under(position);
                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location: position,
                        serial: SERIAL_COUNTER.next_serial(),
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
                self.pointer_moved(&pointer);
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let Some(output) = self.output() else {
                    return;
                };
                let Some(geometry) = self.space.output_geometry(&output) else {
                    return;
                };
                let position = event.position_transformed(geometry.size) + geometry.loc.to_f64();
                let under = self.surface_under(position);
                let pointer = self.seat.get_pointer().expect("a pointer is added at start");
                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location: position,
                        serial: SERIAL_COUNTER.next_serial(),
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
                self.pointer_moved(&pointer);
            }
            InputEvent::PointerButton { event } => {
                let pointer = self.seat.get_pointer().expect("a pointer is added at start");
                let serial = SERIAL_COUNTER.next_serial();
                if event.state() == ButtonState::Pressed && !pointer.is_grabbed() {
                    // Clicking a window brings it forward, as on Windows.
                    let clicked = self
                        .surface_under(pointer.current_location())
                        .and_then(|(surface, _)| {
                            let mut root = surface;
                            while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
                                root = parent;
                            }
                            self.window_for(&root)
                        });
                    if let Some(window) = clicked {
                        self.focus_window(Some(&window));
                    }
                }
                pointer.button(
                    self,
                    &ButtonEvent {
                        button: event.button_code(),
                        state: event.state(),
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::GestureSwipeBegin { event } => self.swipe_begin(event.fingers(), event.time_msec()),
            InputEvent::GestureSwipeUpdate { event } => self.swipe_update(event.delta(), event.time_msec()),
            InputEvent::GestureSwipeEnd { event } => self.swipe_end(event.cancelled(), event.time_msec()),
            InputEvent::GesturePinchBegin { event } => self.pinch_begin(event.fingers(), event.time_msec()),
            InputEvent::GesturePinchUpdate { event } => {
                self.pinch_update(event.delta(), event.scale(), event.rotation(), event.time_msec())
            }
            InputEvent::GesturePinchEnd { event } => self.pinch_end(event.cancelled(), event.time_msec()),
            InputEvent::GestureHoldBegin { event } => self.hold_begin(event.fingers(), event.time_msec()),
            InputEvent::GestureHoldEnd { event } => self.hold_end(event.cancelled(), event.time_msec()),
            InputEvent::PointerAxis { event } => {
                let source = event.source();
                let amount = |axis| {
                    event
                        .amount(axis)
                        .unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0)
                };
                let mut frame = AxisFrame::new(event.time_msec()).source(source);
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let value = amount(axis);
                    if value != 0.0 {
                        frame = frame.value(axis, value);
                        if let Some(steps) = event.amount_v120(axis) {
                            frame = frame.v120(axis, steps as i32);
                        }
                    }
                    if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                        frame = frame.stop(axis);
                    }
                }
                let pointer = self.seat.get_pointer().expect("a pointer is added at start");
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }

    /// Keeps the pointer on the screens.
    fn clamp_to_screens(&self, position: Point<f64, Logical>) -> Point<f64, Logical> {
        let screens: Vec<_> = self
            .space
            .outputs()
            .filter_map(|o| self.space.output_geometry(o))
            .collect();
        if screens.iter().any(|g| g.to_f64().contains(position)) || screens.is_empty() {
            return position;
        }
        // Outside every screen: move it to the nearest point of the nearest one.
        let clamp = |g: &smithay::utils::Rectangle<i32, Logical>| {
            let g = g.to_f64();
            let x = position.x.clamp(g.loc.x, g.loc.x + g.size.w - 1.0);
            let y = position.y.clamp(g.loc.y, g.loc.y + g.size.h - 1.0);
            Point::<f64, Logical>::from((x, y))
        };
        screens
            .iter()
            .map(clamp)
            .min_by(|a, b| {
                let distance =
                    |p: &Point<f64, Logical>| (p.x - position.x).powi(2) + (p.y - position.y).powi(2);
                distance(a).total_cmp(&distance(b))
            })
            .unwrap_or(position)
    }

    /// The window that has the keyboard.
    pub fn focused_window(&self) -> Option<smithay::desktop::Window> {
        let focus = self.keyboard().current_focus()?;
        self.window_for(&focus)
    }

    /// While locked, the keys go to the lock screen, except switching to a
    /// text console, and Win+L when the lock program is gone.
    fn locked_key(
        &mut self,
        modifiers: &smithay::input::keyboard::ModifiersState,
        sym: Keysym,
        pressed: bool,
    ) -> FilterResult<Shortcut> {
        self.super_alone = false;
        if !pressed {
            return FilterResult::Forward;
        }
        let raw = sym.raw();
        if modifiers.ctrl
            && modifiers.alt
            && (Keysym::XF86_Switch_VT_1.raw()..=Keysym::XF86_Switch_VT_12.raw()).contains(&raw)
        {
            return FilterResult::Intercept(Shortcut::Console(
                (raw - Keysym::XF86_Switch_VT_1.raw() + 1) as i32,
            ));
        }
        if modifiers.logo && matches!(sym, Keysym::l | Keysym::L) && !self.lock.has_program() {
            return FilterResult::Intercept(Shortcut::Lock);
        }
        FilterResult::Forward
    }

    pub fn shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::Lock => crate::spawn("horizon-lock"),
            Shortcut::ShowDesktop => {
                // Pressed again: the windows come back, as on Windows.
                if self.space.elements().next().is_none() && !self.desktop_hidden.is_empty() {
                    self.bring_back();
                } else {
                    self.show_desktop();
                }
            }
            Shortcut::Start => crate::spawn("horizon-shell --toggle start"),
            Shortcut::Close => {
                let focus = self.keyboard().current_focus();
                if let Some(window) = focus.and_then(|surface| self.window_for(&surface)) {
                    if let Some(toplevel) = window.toplevel() {
                        toplevel.send_close();
                    }
                }
            }
            // The shell shows the windows to choose from; without it, the
            // next window comes forward.
            Shortcut::Switch if ask_shell("switch") => self.switching = true,
            Shortcut::Switch | Shortcut::NextWindow => {
                // The window at the back comes to the front, so repeated
                // presses go through every window.
                let next = self.space.elements().next().cloned();
                self.focus_window(next.as_ref());
            }
            Shortcut::Quit => self.loop_signal.stop(),
            Shortcut::Snap(side) => {
                if let Some(window) = self.focused_window() {
                    self.snap(&window, side);
                }
            }
            Shortcut::Maximize => {
                if let Some(window) = self.focused_window() {
                    // A window in a half goes to that half's top quarter,
                    // as on Windows.
                    match Horizon::snapped_zone(&window) {
                        Some(Zone::Left) => self.snap_to(&window, Zone::TopLeft),
                        Some(Zone::Right) => self.snap_to(&window, Zone::TopRight),
                        Some(Zone::BottomLeft) => self.snap_to(&window, Zone::Left),
                        Some(Zone::BottomRight) => self.snap_to(&window, Zone::Right),
                        _ => {
                            let on = !Horizon::is_maximized(&window);
                            self.maximize(&window, on);
                        }
                    }
                }
            }
            Shortcut::Minimize => {
                if let Some(window) = self.focused_window() {
                    match Horizon::snapped_zone(&window) {
                        Some(Zone::Left) => self.snap_to(&window, Zone::BottomLeft),
                        Some(Zone::Right) => self.snap_to(&window, Zone::BottomRight),
                        Some(Zone::TopLeft) => self.snap_to(&window, Zone::Left),
                        Some(Zone::TopRight) => self.snap_to(&window, Zone::Right),
                        _ if Horizon::is_maximized(&window) => self.maximize(&window, false),
                        _ => self.minimize(&window),
                    }
                }
            }
            Shortcut::NewDesktop => self.new_desktop(),
            Shortcut::CloseDesktop => self.close_desktop(),
            Shortcut::NextDesktop(forward) => {
                if let Some(to) = self.desktop_beside(forward) {
                    self.switch_desktop(to);
                }
            }
            Shortcut::MoveToDesktop(forward) => {
                if let (Some(window), Some(to)) = (self.focused_window(), self.desktop_beside(forward)) {
                    self.move_window_to_desktop(&window, to);
                }
            }
            Shortcut::Run(command) => crate::spawn(command),
            Shortcut::Screenshot => {
                let pictures = std::env::var_os("HOME").map(|home| {
                    std::path::PathBuf::from(home)
                        .join("Pictures")
                        .join("Screenshots")
                });
                if let Some(dir) = pictures {
                    if std::fs::create_dir_all(&dir).is_ok() {
                        let name = format!("Screenshot {}.png", crate::timestamp());
                        self.screenshots.push((dir.join(name), None));
                        self.redraw();
                    }
                }
            }
            Shortcut::Record => self.toggle_recording(),
            Shortcut::Console(number) => {
                if let Some(switch) = self.switch_console.as_mut() {
                    switch(number);
                }
            }
        }
    }
}

/// Asks the shell to open a panel (as `horizon-shell --toggle` does, without
/// starting a process). False when the shell is not running.
fn ask_shell(panel: &str) -> bool {
    use std::io::Write;
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return false;
    };
    let socket = std::path::Path::new(&dir).join("horizon-shell.sock");
    std::os::unix::net::UnixStream::connect(socket)
        .and_then(|mut stream| writeln!(stream, "{panel}"))
        .is_ok()
}

impl Horizon {
    /// A frame for a pointer move. Only the pointer is drawn again, unless a
    /// window is being moved or resized with it.
    fn pointer_moved(&mut self, pointer: &smithay::input::pointer::PointerHandle<Self>) {
        if pointer.is_grabbed() {
            self.redraw();
        } else {
            self.needs_redraw = true;
        }
    }
}

/// The laptop's volume, brightness and media keys.
fn special_key(sym: Keysym) -> Option<&'static str> {
    Some(match sym {
        Keysym::XF86_AudioRaiseVolume => "horizon-keys volume-up",
        Keysym::XF86_AudioLowerVolume => "horizon-keys volume-down",
        Keysym::XF86_AudioMute => "horizon-keys mute",
        Keysym::XF86_AudioMicMute => "horizon-keys mic-mute",
        Keysym::XF86_MonBrightnessUp => "horizon-keys brightness-up",
        Keysym::XF86_MonBrightnessDown => "horizon-keys brightness-down",
        Keysym::XF86_AudioPlay | Keysym::XF86_AudioPause => "horizon-keys play-pause",
        Keysym::XF86_AudioNext => "horizon-keys next",
        Keysym::XF86_AudioPrev => "horizon-keys previous",
        _ => return None,
    })
}
