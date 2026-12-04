//! Touchpad gestures, as on a Windows laptop.
//!
//! - Three or four fingers belong to the desktop:
//!   - swipe **down**: show the desktop (minimise every window);
//!   - swipe **up**: bring those windows back, or open the Start menu;
//!   - swipe **left** or **right**: switch to the previous or next window.
//! - Two-finger pinch, and every gesture the desktop does not use, go to
//!   the app under the pointer (for example to zoom in a browser or photo
//!   viewer), through the `pointer-gestures` protocol.
//!
//! Two-finger scrolling and tapping are scroll and click events, not
//! gestures; libinput turns them on in [`crate::hardware`].

use smithay::input::pointer::{
    GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent,
    GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent,
    PointerHandle,
};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::input::Shortcut;
use crate::state::Horizon;

/// How far, in touchpad units (about screen pixels), the fingers must move
/// before a swipe counts.
const SWIPE_DISTANCE: f64 = 60.0;

/// A swipe in progress.
#[derive(Debug, Clone, Copy)]
pub enum Swipe {
    /// Three or more fingers: the desktop follows it.
    Desktop { moved: Point<f64, Logical> },
    /// Fewer fingers: passed on to the app.
    App,
}

/// What a finished desktop swipe does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeAction {
    ShowDesktop,
    BringBack,
    PreviousWindow,
    NextWindow,
}

/// Decides what a desktop swipe that moved by `moved` does: the main
/// direction wins, and short swipes do nothing.
pub fn swipe_action(moved: Point<f64, Logical>) -> Option<SwipeAction> {
    let (x, y) = (moved.x, moved.y);
    if x.abs().max(y.abs()) < SWIPE_DISTANCE {
        return None;
    }
    Some(if y.abs() >= x.abs() {
        if y > 0.0 {
            SwipeAction::ShowDesktop
        } else {
            SwipeAction::BringBack
        }
    } else if x > 0.0 {
        SwipeAction::NextWindow
    } else {
        SwipeAction::PreviousWindow
    })
}

impl Horizon {
    fn pointer(&self) -> PointerHandle<Self> {
        self.seat.get_pointer().expect("a pointer is added at start")
    }

    pub fn swipe_begin(&mut self, fingers: u32, time: u32) {
        if fingers >= 3 {
            self.swipe = Some(Swipe::Desktop {
                moved: Point::default(),
            });
            return;
        }
        self.swipe = Some(Swipe::App);
        let event = GestureSwipeBeginEvent {
            serial: SERIAL_COUNTER.next_serial(),
            time,
            fingers,
        };
        self.pointer().gesture_swipe_begin(self, &event);
    }

    pub fn swipe_update(&mut self, delta: Point<f64, Logical>, time: u32) {
        match &mut self.swipe {
            Some(Swipe::Desktop { moved }) => *moved += delta,
            Some(Swipe::App) => {
                self.pointer()
                    .gesture_swipe_update(self, &GestureSwipeUpdateEvent { time, delta });
            }
            None => {}
        }
    }

    pub fn swipe_end(&mut self, cancelled: bool, time: u32) {
        match self.swipe.take() {
            Some(Swipe::Desktop { moved }) if !cancelled => {
                if let Some(action) = swipe_action(moved) {
                    self.swipe_action(action);
                }
            }
            Some(Swipe::App) => {
                let event = GestureSwipeEndEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time,
                    cancelled,
                };
                self.pointer().gesture_swipe_end(self, &event);
            }
            _ => {}
        }
    }

    fn swipe_action(&mut self, action: SwipeAction) {
        if self.lock.locked {
            return;
        }
        match action {
            SwipeAction::ShowDesktop => self.show_desktop(),
            SwipeAction::BringBack => {
                if self.desktop_hidden.is_empty() {
                    self.shortcut(Shortcut::Start);
                } else {
                    self.bring_back();
                }
            }
            SwipeAction::NextWindow => self.shortcut(Shortcut::NextWindow),
            SwipeAction::PreviousWindow => self.previous_window(),
        }
        self.needs_redraw = true;
    }

    /// Minimises every window, remembering them for [`Self::bring_back`].
    pub fn show_desktop(&mut self) {
        let shown: Vec<_> = self.space.elements().cloned().collect();
        if shown.is_empty() {
            return;
        }
        for window in &shown {
            self.minimize(window);
        }
        self.desktop_hidden = shown;
    }

    /// Brings back the windows "show desktop" hid, in their old order.
    pub fn bring_back(&mut self) {
        for window in std::mem::take(&mut self.desktop_hidden) {
            if self.minimized.contains(&window) {
                self.activate(&window);
            }
        }
    }

    /// The opposite of Alt+Tab: the front window goes to the back and the
    /// one behind it comes forward.
    pub fn previous_window(&mut self) {
        let windows: Vec<_> = self.space.elements().cloned().collect();
        if windows.len() < 2 {
            return;
        }
        let front = windows.len() - 1;
        for window in &windows[..front] {
            self.space.raise_element(window, false);
        }
        self.focus_window(Some(&windows[front - 1]));
    }

    pub fn pinch_begin(&mut self, fingers: u32, time: u32) {
        let event = GesturePinchBeginEvent {
            serial: SERIAL_COUNTER.next_serial(),
            time,
            fingers,
        };
        self.pointer().gesture_pinch_begin(self, &event);
    }

    pub fn pinch_update(&mut self, delta: Point<f64, Logical>, scale: f64, rotation: f64, time: u32) {
        let event = GesturePinchUpdateEvent {
            time,
            delta,
            scale,
            rotation,
        };
        self.pointer().gesture_pinch_update(self, &event);
    }

    pub fn pinch_end(&mut self, cancelled: bool, time: u32) {
        let event = GesturePinchEndEvent {
            serial: SERIAL_COUNTER.next_serial(),
            time,
            cancelled,
        };
        self.pointer().gesture_pinch_end(self, &event);
    }

    pub fn hold_begin(&mut self, fingers: u32, time: u32) {
        let event = GestureHoldBeginEvent {
            serial: SERIAL_COUNTER.next_serial(),
            time,
            fingers,
        };
        self.pointer().gesture_hold_begin(self, &event);
    }

    pub fn hold_end(&mut self, cancelled: bool, time: u32) {
        let event = GestureHoldEndEvent {
            serial: SERIAL_COUNTER.next_serial(),
            time,
            cancelled,
        };
        self.pointer().gesture_hold_end(self, &event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(x: f64, y: f64) -> Point<f64, Logical> {
        Point::from((x, y))
    }

    #[test]
    fn short_swipes_do_nothing() {
        assert_eq!(swipe_action(moved(20.0, -30.0)), None);
    }

    #[test]
    fn main_direction_wins() {
        assert_eq!(swipe_action(moved(10.0, 200.0)), Some(SwipeAction::ShowDesktop));
        assert_eq!(swipe_action(moved(-30.0, -150.0)), Some(SwipeAction::BringBack));
        assert_eq!(swipe_action(moved(120.0, 40.0)), Some(SwipeAction::NextWindow));
        assert_eq!(
            swipe_action(moved(-90.0, 10.0)),
            Some(SwipeAction::PreviousWindow)
        );
    }
}
