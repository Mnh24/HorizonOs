//! Keyboard and mouse: pass events to the right program, and handle the
//! keys that belong to the desktop rather than to an app.

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, KeyState,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
};
use smithay::input::keyboard::{FilterResult, Keysym};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::utils::SERIAL_COUNTER;

use crate::state::Horizon;

/// Keys the desktop handles itself, as on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// The Windows key on its own: open or close the Start menu.
    Start,
    /// Alt+F4: close the active window.
    Close,
    /// Alt+Tab: switch to the next window.
    NextWindow,
    /// Ctrl+Alt+Backspace: leave the desktop.
    Quit,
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
                        if pressed {
                            state.super_alone = false;
                            if modifiers.alt && sym == Keysym::F4 {
                                return FilterResult::Intercept(Shortcut::Close);
                            }
                            if modifiers.alt && sym == Keysym::Tab {
                                return FilterResult::Intercept(Shortcut::NextWindow);
                            }
                            if modifiers.ctrl && modifiers.alt && sym == Keysym::BackSpace {
                                return FilterResult::Intercept(Shortcut::Quit);
                            }
                        }
                        FilterResult::Forward
                    },
                );
                if let Some(shortcut) = shortcut {
                    self.shortcut(shortcut);
                }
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
                self.needs_redraw = true;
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

    pub fn shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::Start => crate::spawn("horizon-shell --toggle start"),
            Shortcut::Close => {
                let focus = self.keyboard().current_focus();
                if let Some(window) = focus.and_then(|surface| self.window_for(&surface)) {
                    if let Some(toplevel) = window.toplevel() {
                        toplevel.send_close();
                    }
                }
            }
            Shortcut::NextWindow => {
                // The window at the back comes to the front, so repeated
                // presses go through every window.
                let next = self.space.elements().next().cloned();
                self.focus_window(next.as_ref());
            }
            Shortcut::Quit => self.loop_signal.stop(),
        }
    }
}
