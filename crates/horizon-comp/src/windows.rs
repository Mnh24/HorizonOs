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

/// Which half of the screen to snap a window to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Horizon {
    /// Every app window, shown or minimised.
    pub fn all_windows(&self) -> Vec<Window> {
        let mut windows: Vec<Window> = self.space.elements().cloned().collect();
        windows.extend(self.minimized.iter().cloned());
        windows
    }

    fn set_geometry(&mut self, window: &Window, area: Rectangle<i32, Logical>, maximized: bool) {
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
        }
        self.focus_window(Some(window));
        self.announce_windows();
    }

    pub fn is_maximized(window: &Window) -> bool {
        window
            .toplevel()
            .is_some_and(|t| t.current_state().states.contains(xdg_toplevel::State::Maximized))
    }

    /// Snaps `window` to one half of the screen (Win+Left, Win+Right).
    pub fn snap(&mut self, window: &Window, side: Side) {
        let (Some(area), Some(location)) = (self.usable_area(), self.space.element_location(window)) else {
            return;
        };
        extra(window)
            .restore
            .borrow_mut()
            .get_or_insert(Rectangle::new(location, window.geometry().size));
        let half = area.size.w / 2;
        let x = match side {
            Side::Left => area.loc.x,
            Side::Right => area.loc.x + area.size.w - half,
        };
        self.set_geometry(
            window,
            Rectangle::new((x, area.loc.y).into(), (half, area.size.h).into()),
            false,
        );
        self.focus_window(Some(window));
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
        let focus = self.keyboard().current_focus();
        let display = self.display_handle.clone();
        for window in self.all_windows() {
            let Some(toplevel) = window.toplevel() else {
                continue;
            };
            let surface = toplevel.wl_surface().clone();
            let (title, app_id) = with_states(&surface, |states| {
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
            });
            let now = Announced {
                title,
                app_id,
                activated: focus.as_ref() == Some(&surface),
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
            handle::Request::Close => {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.send_close();
                }
            }
            handle::Request::Destroy => {
                extra(window).handles.borrow_mut().retain(|h| h != handle);
            }
            _ => {}
        }
    }
}
