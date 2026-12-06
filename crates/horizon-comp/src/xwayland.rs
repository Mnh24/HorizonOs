//! Older apps that only speak X11 (Wine and the Windows programs it runs,
//! Steam, some games and tools) run through XWayland: an X server that
//! shows each X11 window as a Wayland surface. horizon-comp starts it,
//! acts as its window manager (`X11Wm`), and puts its windows in the same
//! space as the others, so they get the taskbar, snapping, Task View and
//! virtual desktops like any app.
//!
//! The X display (`DISPLAY=:N`) is given to programs started from here, and
//! written to `$XDG_RUNTIME_DIR/horizon-x11-display` for the session.

use std::os::unix::io::OwnedFd;
use std::path::PathBuf;
use std::process::Stdio;

use smithay::desktop::Window;
use smithay::input::pointer::Focus;
use smithay::reexports::calloop::EventLoop;
use smithay::utils::{Logical, Rectangle, SERIAL_COUNTER};
use smithay::wayland::selection::data_device::{
    clear_data_device_selection, current_data_device_selection_userdata,
    request_data_device_client_selection, set_data_device_selection,
};
use smithay::wayland::selection::SelectionTarget;
use smithay::wayland::xwayland_shell::{XWaylandShellHandler, XWaylandShellState};
use smithay::xwayland::xwm::{Reorder, ResizeEdge, XwmId};
use smithay::xwayland::{X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler};

use crate::grabs::MoveSurfaceGrab;
use crate::state::Horizon;

fn display_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("horizon-x11-display"))
}

/// Starts XWayland. Programs can connect at once: XWayland answers them
/// as soon as it is ready.
pub fn start(event_loop: &EventLoop<'static, Horizon>, state: &mut Horizon) {
    let spawned = XWayland::spawn(
        &state.display_handle,
        None,
        std::iter::empty::<(String, String)>(),
        true,
        Stdio::null(),
        Stdio::null(),
        |_| {},
    );
    let (xwayland, client) = match spawned {
        Ok(started) => started,
        Err(problem) => {
            eprintln!("horizon-comp: XWayland could not start ({problem}); X11 apps will not open");
            return;
        }
    };
    let number = xwayland.display_number();
    state.x11_display = Some(number);
    if let Some(file) = display_file() {
        let _ = std::fs::write(file, format!(":{number}\n"));
    }
    let handle = event_loop.handle();
    let wm_handle = handle.clone();
    let inserted = handle.insert_source(xwayland, move |event, _, state| match event {
        XWaylandEvent::Ready { x11_socket, .. } => {
            match X11Wm::start_wm(wm_handle.clone(), x11_socket, client.clone()) {
                Ok(wm) => state.xwm = Some(wm),
                Err(problem) => eprintln!("horizon-comp: the X11 window manager could not start: {problem}"),
            }
        }
        XWaylandEvent::Error => {
            eprintln!("horizon-comp: XWayland stopped while starting; X11 apps will not open");
            if let Some(file) = display_file() {
                let _ = std::fs::remove_file(file);
            }
        }
    });
    if let Err(problem) = inserted {
        eprintln!("horizon-comp: XWayland could not be watched: {problem}");
    }
}

/// Removes the display file when the compositor ends.
pub fn stopped() {
    if let Some(file) = display_file() {
        let _ = std::fs::remove_file(file);
    }
}

impl Horizon {
    /// The space's window for an X11 window.
    pub fn x11_window(&self, surface: &X11Surface) -> Option<Window> {
        self.space
            .elements()
            .chain(self.minimized.iter())
            .find(|w| w.x11_surface() == Some(surface))
            .cloned()
    }

    /// Tells X11 windows where they are, so their menus open in the right
    /// place. Only windows that moved are told.
    pub fn sync_x11_positions(&self) {
        for window in self.space.elements() {
            let Some(x11) = window.x11_surface() else {
                continue;
            };
            if x11.is_override_redirect() {
                continue;
            }
            let Some(location) = self.space.element_location(window) else {
                continue;
            };
            let geometry = x11.geometry();
            if geometry.loc != location {
                let _ = x11.configure(Rectangle::new(location, geometry.size));
            }
        }
    }

    fn forget_x11(&mut self, surface: &X11Surface) {
        let Some(window) = self
            .x11_window(surface)
            .or_else(|| self.desktops.find_parked_x11(surface))
        else {
            return;
        };
        let managed = !surface.is_override_redirect();
        if managed {
            self.announce_closed(&window);
        }
        self.space.unmap_elem(&window);
        self.minimized.retain(|w| w != &window);
        self.desktops.forget(&window);
        if managed {
            let next = self
                .space
                .elements()
                .rev()
                .find(|w| !crate::windows::is_popup(w))
                .cloned();
            self.focus_window(next.as_ref());
        }
        self.redraw();
    }
}

impl XWaylandShellHandler for Horizon {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell_state
    }
}

impl XwmHandler for Horizon {
    fn xwm_state(&mut self, _: XwmId) -> &mut X11Wm {
        self.xwm
            .as_mut()
            .expect("X11 events come only once the window manager runs")
    }

    fn new_window(&mut self, _: XwmId, _: X11Surface) {}

    fn new_override_redirect_window(&mut self, _: XwmId, _: X11Surface) {}

    fn map_window_request(&mut self, _: XwmId, surface: X11Surface) {
        if surface.set_mapped(true).is_err() {
            return;
        }
        let window = Window::new_x11_window(surface.clone());
        crate::windows::mark_placed(&window);
        let location = self.new_window_position(&window);
        self.space.map_element(window.clone(), location, true);
        let _ = surface.configure(Rectangle::new(location, surface.geometry().size));
        self.focus_window(Some(&window));
    }

    fn mapped_override_redirect_window(&mut self, _: XwmId, surface: X11Surface) {
        // Menus, tooltips and drop-down lists: where the app put them.
        let location = surface.geometry().loc;
        let window = Window::new_x11_window(surface);
        crate::windows::mark_placed(&window);
        self.space.map_element(window, location, true);
        self.redraw();
    }

    fn unmapped_window(&mut self, _: XwmId, surface: X11Surface) {
        self.forget_x11(&surface);
        if !surface.is_override_redirect() {
            let _ = surface.set_mapped(false);
        }
    }

    fn destroyed_window(&mut self, _: XwmId, surface: X11Surface) {
        self.forget_x11(&surface);
    }

    fn configure_request(
        &mut self,
        _: XwmId,
        surface: X11Surface,
        x: Option<i32>,
        y: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        _: Option<Reorder>,
    ) {
        let mut geometry = surface.geometry();
        let managed = self
            .x11_window(&surface)
            .filter(|_| !surface.is_override_redirect());
        // Windows the user arranges keep their place; they may change size.
        if managed.is_none() {
            if let Some(x) = x {
                geometry.loc.x = x;
            }
            if let Some(y) = y {
                geometry.loc.y = y;
            }
        }
        if let Some(w) = w {
            geometry.size.w = w as i32;
        }
        if let Some(h) = h {
            geometry.size.h = h as i32;
        }
        let _ = surface.configure(geometry);
    }

    fn configure_notify(
        &mut self,
        _: XwmId,
        surface: X11Surface,
        geometry: Rectangle<i32, Logical>,
        _: Option<smithay::xwayland::xwm::X11Window>,
    ) {
        if !surface.is_override_redirect() {
            return;
        }
        if let Some(window) = self.x11_window(&surface) {
            self.space.map_element(window, geometry.loc, false);
            self.redraw();
        }
    }

    fn maximize_request(&mut self, _: XwmId, surface: X11Surface) {
        if let Some(window) = self.x11_window(&surface) {
            self.maximize(&window, true);
        }
    }

    fn unmaximize_request(&mut self, _: XwmId, surface: X11Surface) {
        if let Some(window) = self.x11_window(&surface) {
            self.maximize(&window, false);
        }
    }

    fn fullscreen_request(&mut self, _: XwmId, surface: X11Surface) {
        // Games ask for the whole screen: cover the taskbar too.
        let (Some(window), Some(output)) = (self.x11_window(&surface), self.output()) else {
            return;
        };
        let Some(area) = self.space.output_geometry(&output) else {
            return;
        };
        let _ = surface.set_fullscreen(true);
        let _ = surface.configure(area);
        self.space.map_element(window.clone(), area.loc, true);
        self.focus_window(Some(&window));
    }

    fn unfullscreen_request(&mut self, _: XwmId, surface: X11Surface) {
        let _ = surface.set_fullscreen(false);
        if let Some(window) = self.x11_window(&surface) {
            self.maximize(&window, false);
        }
    }

    fn minimize_request(&mut self, _: XwmId, surface: X11Surface) {
        if let Some(window) = self.x11_window(&surface) {
            self.minimize(&window);
        }
    }

    fn unminimize_request(&mut self, _: XwmId, surface: X11Surface) {
        if let Some(window) = self.x11_window(&surface) {
            self.activate(&window);
        }
    }

    fn resize_request(&mut self, _: XwmId, surface: X11Surface, _: u32, edge: ResizeEdge) {
        let (Some(window), Some(pointer)) = (self.x11_window(&surface), self.seat.get_pointer()) else {
            return;
        };
        let (Some(start_data), Some(location)) =
            (pointer.grab_start_data(), self.space.element_location(&window))
        else {
            return;
        };
        let grab = crate::grabs::X11ResizeGrab {
            start_data,
            window,
            initial: Rectangle::new(location, surface.geometry().size),
            surface,
            edge,
        };
        pointer.set_grab(self, grab, SERIAL_COUNTER.next_serial(), Focus::Clear);
    }

    fn move_request(&mut self, _: XwmId, surface: X11Surface, _: u32) {
        let (Some(window), Some(pointer)) = (self.x11_window(&surface), self.seat.get_pointer()) else {
            return;
        };
        let Some(start_data) = pointer.grab_start_data() else {
            return;
        };
        let Some(initial_window_location) = self.space.element_location(&window) else {
            return;
        };
        let grab = MoveSurfaceGrab {
            start_data,
            window,
            initial_window_location,
            unsnapped: false,
        };
        pointer.set_grab(self, grab, SERIAL_COUNTER.next_serial(), Focus::Clear);
    }

    // Copy and paste between X11 apps and the others.
    fn allow_selection_access(&mut self, _: XwmId, _: SelectionTarget) -> bool {
        true
    }

    fn send_selection(&mut self, _: XwmId, selection: SelectionTarget, mime_type: String, fd: OwnedFd) {
        if selection == SelectionTarget::Clipboard {
            let _ = request_data_device_client_selection(&self.seat, mime_type, fd);
        }
    }

    fn new_selection(&mut self, _: XwmId, selection: SelectionTarget, mime_types: Vec<String>) {
        if selection == SelectionTarget::Clipboard {
            set_data_device_selection(&self.display_handle, &self.seat, mime_types, ());
        }
    }

    fn cleared_selection(&mut self, _: XwmId, selection: SelectionTarget) {
        if selection == SelectionTarget::Clipboard
            && current_data_device_selection_userdata(&self.seat).is_some()
        {
            clear_data_device_selection(&self.display_handle, &self.seat);
        }
    }
}

smithay::delegate_xwayland_shell!(Horizon);
