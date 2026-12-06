//! Window management as on Windows: maximise, minimise, snap to half the
//! screen, and the list of open windows the taskbar shows.
//!
//! The list is served with the `wlr-foreign-toplevel-management` protocol,
//! which the shell already uses with other compositors: every window is
//! announced with its title, app id and state, and the taskbar can ask to
//! activate, minimise or close it.

use std::cell::RefCell;

use smithay::desktop::Window;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1 as Handle},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1 as Manager},
};
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;

use crate::state::Horizon;

/// What the taskbar was last told about a window, so only changes are sent.
#[derive(Default, Clone, PartialEq)]
struct Announced {
    title: String,
    app_id: String,
    activated: bool,
    minimized: bool,
    maximized: bool,
}

/// Kept in each window's user data.
#[derive(Default)]
struct WindowExtra {
    /// One handle per taskbar (protocol client) that is listening.
    handles: RefCell<Vec<Handle>>,
    announced: RefCell<Option<Announced>>,
    /// Where the window was before it was maximised or snapped.
    restore: RefCell<Option<Rectangle<i32, Logical>>>,
    /// Where the window was when it was minimised.
    hidden_at: RefCell<Option<Point<i32, Logical>>>,
    /// The part of the screen it is snapped to.
    zone: RefCell<Option<Zone>>,
}

fn extra(window: &Window) -> &WindowExtra {
    window.user_data().insert_if_missing(WindowExtra::default);
    window.user_data().get::<WindowExtra>().expect("just inserted")
}

/// The protocol's global, and the taskbars bound to it.
pub struct ToplevelList {
    #[allow(dead_code)]
    global: GlobalId,
    managers: Vec<Manager>,
}

impl ToplevelList {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            global: display.create_global::<Horizon, Manager, ()>(3, ()),
            managers: Vec::new(),
        }
    }
}

/// A part of the screen a window can be snapped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Maximize,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// How near the screen's edge the pointer must be, in pixels.
const EDGE: f64 = 4.0;
/// How far from a corner still counts as the corner.
const CORNER: f64 = 120.0;

/// The zone for a pointer at `(x, y)` on a screen of `(w, h)`.
fn zone_for((x, y): (f64, f64), (w, h): (f64, f64)) -> Option<Zone> {
    let left = x <= EDGE;
    let right = x >= w - 1.0 - EDGE;
    let top = y <= EDGE;
    if left || right {
        let zone = if y <= CORNER {
            if left {
                Zone::TopLeft
            } else {
                Zone::TopRight
            }
        } else if y >= h - CORNER {
            if left {
                Zone::BottomLeft
            } else {
                Zone::BottomRight
            }
        } else if left {
            Zone::Left
        } else {
            Zone::Right
        };
        return Some(zone);
    }
    if top {
        return Some(if x <= CORNER {
            Zone::TopLeft
        } else if x >= w - CORNER {
            Zone::TopRight
        } else {
            Zone::Maximize
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_corners_snap() {
        let screen = (1366.0, 768.0);
        assert_eq!(zone_for((0.0, 400.0), screen), Some(Zone::Left));
        assert_eq!(zone_for((1365.0, 400.0), screen), Some(Zone::Right));
        assert_eq!(zone_for((600.0, 0.0), screen), Some(Zone::Maximize));
        assert_eq!(zone_for((0.0, 10.0), screen), Some(Zone::TopLeft));
        assert_eq!(zone_for((1365.0, 760.0), screen), Some(Zone::BottomRight));
        assert_eq!(zone_for((30.0, 0.0), screen), Some(Zone::TopLeft));
        assert_eq!(zone_for((600.0, 400.0), screen), None);
    }
}

/// Which half of the screen to snap a window to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// An X11 menu, tooltip or drop-down list: drawn, but not a window of its
/// own in the taskbar, and never given the keyboard.
pub fn is_popup(window: &Window) -> bool {
    window.x11_surface().is_some_and(|x| x.is_override_redirect())
}

/// Marks `window` as already placed, so its first picture does not move it.
pub fn mark_placed(window: &Window) {
    window.user_data().insert_if_missing(|| crate::state::Placed);
}

/// What gets the keyboard when `window` is chosen.
pub fn focus_target(window: &Window) -> Option<crate::focus::KeyboardFocus> {
    if let Some(toplevel) = window.toplevel() {
        return Some(toplevel.wl_surface().clone().into());
    }
    window
        .x11_surface()
        .map(|x| crate::focus::KeyboardFocus::X11(x.clone()))
}

/// Asks `window` to close, as its own close button would.
pub fn close(window: &Window) {
    if let Some(toplevel) = window.toplevel() {
        toplevel.send_close();
    } else if let Some(x11) = window.x11_surface() {
        let _ = x11.close();
    }
}

impl Horizon {
    /// Every app window, shown or minimised.
    pub fn all_windows(&self) -> Vec<Window> {
        let mut windows: Vec<Window> = self.space.elements().filter(|w| !is_popup(w)).cloned().collect();
        windows.extend(self.minimized.iter().cloned());
        windows
    }

    fn set_geometry(&mut self, window: &Window, area: Rectangle<i32, Logical>, maximized: bool) {
        if let Some(x11) = window.x11_surface() {
            let _ = x11.set_maximized(maximized);
            let _ = x11.configure(area);
            self.space.map_element(window.clone(), area.loc, true);
            return;
        }
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        toplevel.with_pending_state(|state| {
            state.size = Some(area.size);
            if maximized {
                state.states.set(xdg_toplevel::State::Maximized);
            } else {
                state.states.unset(xdg_toplevel::State::Maximized);
            }
        });
        toplevel.send_pending_configure();
        self.space.map_element(window.clone(), area.loc, true);
    }

    /// Fills the usable screen with `window`, or puts it back.
    pub fn maximize(&mut self, window: &Window, on: bool) {
        let extra = extra(window);
        extra.zone.borrow_mut().take();
        if on {
            let (Some(area), Some(location)) = (self.usable_area(), self.space.element_location(window))
            else {
                return;
            };
            extra
                .restore
                .borrow_mut()
                .get_or_insert(Rectangle::new(location, window.geometry().size));
            self.set_geometry(window, area, true);
        } else if let Some(previous) = extra.restore.borrow_mut().take() {
            self.set_geometry(window, previous, false);
        } else if let Some(toplevel) = window.toplevel() {
            toplevel.with_pending_state(|state| {
                state.states.unset(xdg_toplevel::State::Maximized);
            });
            toplevel.send_pending_configure();
        } else if let Some(x11) = window.x11_surface() {
            let _ = x11.set_maximized(false);
        }
        self.focus_window(Some(window));
        self.announce_windows();
    }

    pub fn is_maximized(window: &Window) -> bool {
        if let Some(x11) = window.x11_surface() {
            return x11.is_maximized();
        }
        window
            .toplevel()
            .is_some_and(|t| t.current_state().states.contains(xdg_toplevel::State::Maximized))
    }

    /// Snaps `window` to one half of the screen (Win+Left, Win+Right).
    pub fn snap(&mut self, window: &Window, side: Side) {
        let zone = match side {
            Side::Left => Zone::Left,
            Side::Right => Zone::Right,
        };
        self.snap_to(window, zone);
    }

    /// Puts `window` in a part of the screen: a half, a quarter, or all of it.
    pub fn snap_to(&mut self, window: &Window, zone: Zone) {
        if zone == Zone::Maximize {
            self.maximize(window, true);
            return;
        }
        let (Some(area), Some(location)) = (self.zone_area(zone), self.space.element_location(window)) else {
            return;
        };
        extra(window)
            .restore
            .borrow_mut()
            .get_or_insert(Rectangle::new(location, window.geometry().size));
        self.set_geometry(window, area, false);
        *extra(window).zone.borrow_mut() = Some(zone);
        self.focus_window(Some(window));
        self.announce_windows();
    }

    /// The part of the screen `window` is snapped to, if any.
    pub fn snapped_zone(window: &Window) -> Option<Zone> {
        *extra(window).zone.borrow()
    }

    /// The part of the usable screen a zone covers.
    pub fn zone_area(&self, zone: Zone) -> Option<Rectangle<i32, Logical>> {
        let area = self.usable_area()?;
        let (x, y, w, h) = (area.loc.x, area.loc.y, area.size.w, area.size.h);
        let (half_w, half_h) = (w / 2, h / 2);
        let (left, top) = (x, y);
        let (right, bottom) = (x + w - half_w, y + h - half_h);
        let rect = |x: i32, y: i32, w: i32, h: i32| Rectangle::new((x, y).into(), (w, h).into());
        Some(match zone {
            Zone::Maximize => area,
            Zone::Left => rect(left, top, half_w, h),
            Zone::Right => rect(right, top, half_w, h),
            Zone::TopLeft => rect(left, top, half_w, half_h),
            Zone::TopRight => rect(right, top, half_w, half_h),
            Zone::BottomLeft => rect(left, bottom, half_w, half_h),
            Zone::BottomRight => rect(right, bottom, half_w, half_h),
        })
    }

    /// The zone a window dragged with the pointer at `pointer` snaps to:
    /// the screen's edges and corners, as on Windows.
    pub fn zone_at(&self, pointer: Point<f64, Logical>) -> Option<Zone> {
        let output = self.output()?;
        let screen = self.space.output_geometry(&output)?;
        zone_for(
            (
                pointer.x - f64::from(screen.loc.x),
                pointer.y - f64::from(screen.loc.y),
            ),
            (f64::from(screen.size.w), f64::from(screen.size.h)),
        )
    }

    /// Dragging a snapped or maximised window gives it back its old size.
    /// Returns the new width, so the pointer can keep its place in it.
    pub fn unsnap_for_drag(&mut self, window: &Window) -> Option<i32> {
        extra(window).zone.borrow_mut().take();
        let previous = extra(window).restore.borrow_mut().take()?;
        if let Some(toplevel) = window.toplevel() {
            toplevel.with_pending_state(|state| {
                state.size = Some(previous.size);
                state.states.unset(xdg_toplevel::State::Maximized);
            });
            toplevel.send_pending_configure();
        } else if let Some(x11) = window.x11_surface() {
            let _ = x11.set_maximized(false);
            let location = self.space.element_location(window).unwrap_or_default();
            let _ = x11.configure(Rectangle::new(location, previous.size));
        }
        self.announce_windows();
        Some(previous.size.w)
    }

    /// Hides `window` until it is chosen again in the taskbar.
    pub fn minimize(&mut self, window: &Window) {
        if self.minimized.contains(window) {
            return;
        }
        *extra(window).hidden_at.borrow_mut() = self.space.element_location(window);
        self.space.unmap_elem(window);
        self.minimized.push(window.clone());
        let next = self.space.elements().last().cloned();
        self.focus_window(next.as_ref());
        self.announce_windows();
    }

    /// Shows a minimised window again and gives it the keyboard.
    pub fn activate(&mut self, window: &Window) {
        if let Some(index) = self.minimized.iter().position(|w| w == window) {
            let window = self.minimized.remove(index);
            let extra = extra(&window);
            let location = extra
                .hidden_at
                .borrow_mut()
                .take()
                .or_else(|| extra.restore.borrow().map(|r| r.loc))
                .or_else(|| self.usable_area().map(|a| a.loc))
                .unwrap_or_default();
            self.space.map_element(window, location, true);
        }
        self.focus_window(Some(window));
        self.announce_windows();
    }

    /// Tells every taskbar about windows that are new or have changed.
    pub fn announce_windows(&mut self) {
        let focused = self.focused_window();
        let display = self.display_handle.clone();
        for window in self.all_windows() {
            let (title, app_id) = if let Some(x11) = window.x11_surface() {
                (x11.title(), x11.class())
            } else if let Some(toplevel) = window.toplevel() {
                with_states(toplevel.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<XdgToplevelSurfaceData>()
                        .map(|data| {
                            let data = data.lock().unwrap();
                            (
                                data.title.clone().unwrap_or_default(),
                                data.app_id.clone().unwrap_or_default(),
                            )
                        })
                        .unwrap_or_default()
                })
            } else {
                continue;
            };
            let now = Announced {
                title,
                app_id,
                activated: focused.as_ref() == Some(&window),
                minimized: self.minimized.contains(&window),
                maximized: Self::is_maximized(&window),
            };
            let extra = extra(&window);

            // Taskbars that do not know this window yet get a new handle.
            for manager in &self.managers().clone() {
                let known = extra
                    .handles
                    .borrow()
                    .iter()
                    .any(|h| h.client() == manager.client());
                if known {
                    continue;
                }
                let Some(client) = manager.client() else {
                    continue;
                };
                let Ok(handle) =
                    client.create_resource::<Handle, _, Horizon>(&display, manager.version(), window.clone())
                else {
                    continue;
                };
                manager.toplevel(&handle);
                extra.handles.borrow_mut().push(handle.clone());
                send(&handle, &now);
            }

            if extra.announced.borrow().as_ref() != Some(&now) {
                for handle in extra.handles.borrow().iter() {
                    send(handle, &now);
                }
                *extra.announced.borrow_mut() = Some(now);
            }
        }
    }

    /// Where a minimised window comes back.
    pub fn minimized_location(&self, window: &Window) -> Option<Point<i32, Logical>> {
        *extra(window).hidden_at.borrow()
    }

    pub fn set_minimized_location(&self, window: &Window, location: Point<i32, Logical>) {
        *extra(window).hidden_at.borrow_mut() = Some(location);
    }

    /// The taskbars stop listing `window` (it went to another desktop);
    /// it is announced again when it comes back.
    /// The numbers taskbars know `window` by.
    pub fn handle_ids(&self, window: &Window) -> Vec<u32> {
        extra(window)
            .handles
            .borrow()
            .iter()
            .map(|h| h.id().protocol_id())
            .collect()
    }

    pub fn forget_handles(&self, window: &Window) {
        let extra = extra(window);
        for handle in extra.handles.borrow_mut().drain(..) {
            handle.closed();
        }
        *extra.announced.borrow_mut() = None;
    }

    /// Tells every taskbar a window has closed.
    pub fn announce_closed(&mut self, window: &Window) {
        for handle in extra(window).handles.borrow_mut().drain(..) {
            handle.closed();
        }
        self.minimized.retain(|w| w != window);
    }

    fn managers(&self) -> &Vec<Manager> {
        &self.toplevel_list.managers
    }
}

fn send(handle: &Handle, state: &Announced) {
    handle.title(state.title.clone());
    handle.app_id(state.app_id.clone());
    let mut states: Vec<u8> = Vec::new();
    let mut push = |value: handle::State| states.extend_from_slice(&(value as u32).to_ne_bytes());
    if state.activated {
        push(handle::State::Activated);
    }
    if state.minimized {
        push(handle::State::Minimized);
    }
    if state.maximized {
        push(handle::State::Maximized);
    }
    handle.state(states);
    handle.done();
}

impl GlobalDispatch<Manager, ()> for Horizon {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(resource, ());
        state.toplevel_list.managers.push(manager);
        state.announce_windows();
    }
}

impl Dispatch<Manager, ()> for Horizon {
    fn request(
        state: &mut Self,
        _: &Client,
        manager: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let manager::Request::Stop = request {
            manager.finished();
            state.toplevel_list.managers.retain(|m| m != manager);
        }
    }

    fn destroyed(
        state: &mut Self,
        _: smithay::reexports::wayland_server::backend::ClientId,
        manager: &Manager,
        _: &(),
    ) {
        state.toplevel_list.managers.retain(|m| m != manager);
    }
}

impl Dispatch<Handle, Window> for Horizon {
    fn request(
        state: &mut Self,
        _: &Client,
        handle: &Handle,
        request: handle::Request,
        window: &Window,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            handle::Request::Activate { .. } => state.activate(window),
            handle::Request::SetMinimized => state.minimize(window),
            handle::Request::UnsetMinimized => state.activate(window),
            handle::Request::SetMaximized => state.maximize(window, true),
            handle::Request::UnsetMaximized => state.maximize(window, false),
            handle::Request::Close => close(window),
            handle::Request::Destroy => {
                extra(window).handles.borrow_mut().retain(|h| h != handle);
            }
            _ => {}
        }
    }
}
