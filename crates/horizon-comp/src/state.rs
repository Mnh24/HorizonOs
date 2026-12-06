//! The compositor's state and the Wayland protocols it speaks.
//!
//! Structure follows Smithay's own minimal example ("smallvil"), extended
//! with the layer-shell protocol (the taskbar, Start menu and wallpaper are
//! layer surfaces) and simple Windows-like window placement and focus.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Instant;

use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::{
    find_popup_root_surface, get_popup_toplevel_coords, layer_map_for_output, LayerSurface, PopupKind,
    PopupManager, Space, Window, WindowSurfaceType,
};
use smithay::input::pointer::{CursorImageStatus, Focus, GrabStartData as PointerGrabStartData};
use smithay::input::{keyboard::KeyboardHandle, Seat, SeatHandler, SeatState};
use smithay::output::Output;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{EventLoop, Interest, LoopSignal, Mode, PostAction};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface};
use smithay::reexports::wayland_server::{Client, Display, DisplayHandle, Resource};
use smithay::utils::{Logical, Point, Rectangle, Serial, SERIAL_COUNTER};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler, CompositorState,
};
use smithay::wayland::output::{OutputHandler, OutputManagerState};
use smithay::wayland::pointer_gestures::PointerGesturesState;
use smithay::wayland::selection::data_device::{
    set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
};
use smithay::wayland::selection::wlr_data_control::{DataControlHandler, DataControlState};
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::session_lock::SessionLockManagerState;
use smithay::wayland::shell::wlr_layer::{
    KeyboardInteractivity, Layer, LayerSurface as WlrLayerSurface, LayerSurfaceData, WlrLayerShellHandler,
    WlrLayerShellState,
};
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState, XdgToplevelSurfaceData,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::viewporter::ViewporterState;

use crate::grabs::{resize_grab, MoveSurfaceGrab, ResizeSurfaceGrab};
use smithay::{
    delegate_compositor, delegate_data_device, delegate_layer_shell, delegate_output,
    delegate_pointer_gestures, delegate_seat, delegate_shm, delegate_viewporter, delegate_xdg_shell,
};

/// The namespace our shell gives its layer surfaces. Only these get frosted
/// glass behind them: other programs' panels are drawn as they are.
pub const SHELL_NAMESPACE: &str = "horizon-shell";

pub struct Horizon {
    pub start_time: Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,
    pub loop_signal: LoopSignal,

    pub space: Space<Window>,
    pub popups: PopupManager,
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    /// Kept alive: it owns the protocol objects that describe the screens.
    #[allow(dead_code)]
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Horizon>,
    pub data_device_state: DataDeviceState,
    /// Lets the clipboard history (cliphist) see what is copied.
    pub data_control_state: DataControlState,
    /// Kept alive: lets programs scale their pictures (the shell needs it).
    #[allow(dead_code)]
    pub viewporter_state: ViewporterState,
    /// Lets apps receive touchpad pinch and swipe gestures (zoom in a
    /// browser or photo viewer). Kept alive.
    #[allow(dead_code)]
    pub pointer_gestures_state: PointerGesturesState,
    /// A three- or four-finger touchpad swipe the desktop is following.
    pub swipe: Option<crate::gestures::Swipe>,
    /// Windows hidden by "show desktop", to bring back in the same order.
    pub desktop_hidden: Vec<Window>,
    /// Lets a lock screen take over the screen (see [`crate::lock`]).
    pub session_lock_state: SessionLockManagerState,
    pub lock: crate::lock::Lock,
    /// What the pointer should look like, as the focused program asked.
    pub cursor: CursorImageStatus,
    /// The window list the taskbar reads.
    pub toplevel_list: crate::windows::ToplevelList,
    /// Minimised windows: not on screen, still in the taskbar.
    pub minimized: Vec<Window>,
    pub seat: Seat<Self>,

    /// Set whenever something on screen may have changed.
    pub needs_redraw: bool,
    /// Something other than the pointer changed since the last frame, so
    /// the windows and the frosted glass must be drawn again. Pointer moves
    /// alone reuse the last drawing, which is much cheaper.
    pub scene_changed: bool,
    /// Where the next new window opens, so windows cascade.
    next_window_offset: i32,
    /// The window that had the keyboard before a layer surface (the Start
    /// menu) took it, so it gets it back when the menu closes.
    focus_before_layer: Option<crate::focus::KeyboardFocus>,
    /// XWayland's window manager, once XWayland is ready.
    pub xwm: Option<smithay::xwayland::X11Wm>,
    pub xwayland_shell_state: smithay::wayland::xwayland_shell::XWaylandShellState,
    /// The X display number (`DISPLAY=:N`) for X11 apps.
    pub x11_display: Option<u32>,
    pub loop_handle: Option<smithay::reexports::calloop::LoopHandle<'static, Horizon>>,
    /// Screenshots asked for over the control socket: where to save each,
    /// and the connection to answer once it is saved.
    /// (A screenshot from the Print key has no one to answer.)
    pub screenshots: Vec<(std::path::PathBuf, Option<std::os::unix::net::UnixStream>)>,
    /// The screen recording going on, if any.
    pub recorder: Option<crate::recorder::Recorder>,
    /// Task View asked for window thumbnails: who to answer.
    pub thumbnail_requests: Vec<std::os::unix::net::UnixStream>,
    /// Switches to a text console; set by the hardware backend.
    pub switch_console: Option<Box<dyn FnMut(i32)>>,
    /// True while the Windows key is held and no other key was pressed, so
    /// releasing it opens the Start menu.
    pub super_alone: bool,
    /// Alt+Tab opened the shell's switcher; letting go of Alt chooses.
    pub switching: bool,
    /// Keyboard languages, mouse, and screen-off and sleep times.
    pub prefs: crate::prefs::Prefs,
    /// Lets a playing video keep the screen on. Kept alive.
    #[allow(dead_code)]
    pub idle_inhibit_state: smithay::wayland::idle_inhibit::IdleInhibitManagerState,
    /// Virtual desktops and the windows on the ones not shown.
    pub desktops: crate::desktops::Desktops,
    /// Where a window being dragged would snap, shown as a light rectangle.
    pub snap_preview: Option<Rectangle<i32, Logical>>,
}

impl Horizon {
    pub fn new<D: 'static>(
        event_loop: &mut EventLoop<D>,
        display: Display<Self>,
        state_of: fn(&mut D) -> &mut Horizon,
    ) -> Self {
        let dh = display.handle();
        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let layer_shell_state = WlrLayerShellState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let data_control_state = DataControlState::new::<Self, _>(&dh, None, |_| true);
        let viewporter_state = ViewporterState::new::<Self>(&dh);
        let pointer_gestures_state = PointerGesturesState::new::<Self>(&dh);
        let session_lock_state = SessionLockManagerState::new::<Self, _>(&dh, |_| true);
        let toplevel_list = crate::windows::ToplevelList::new(&dh);
        let xwayland_shell_state = smithay::wayland::xwayland_shell::XWaylandShellState::new::<Self>(&dh);
        let idle_inhibit_state = smithay::wayland::idle_inhibit::IdleInhibitManagerState::new::<Self>(&dh);

        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "seat0");
        seat.add_keyboard(Default::default(), 400, 30)
            .expect("the default keyboard layout always loads");
        seat.add_pointer();

        let listening = ListeningSocketSource::new_auto().expect("no free Wayland socket name");
        let socket_name = listening.socket_name().to_os_string();
        let handle = event_loop.handle();
        handle
            .insert_source(listening, move |stream, _, data| {
                let state = state_of(data);
                if let Err(problem) = state
                    .display_handle
                    .insert_client(stream, Arc::new(ClientState::default()))
                {
                    eprintln!("horizon-comp: a program could not connect: {problem}");
                }
            })
            .expect("could not listen for programs");
        handle
            .insert_source(
                Generic::new(display, Interest::READ, Mode::Level),
                move |_, display, data| {
                    // Safety: the display is never dropped while the loop runs.
                    let state = state_of(data);
                    unsafe {
                        display.get_mut().dispatch_clients(state).ok();
                    }
                    // Send the answers now: programs often wait for them before
                    // doing anything else, and nothing else may need a frame.
                    let _ = state.display_handle.flush_clients();
                    Ok(PostAction::Continue)
                },
            )
            .expect("could not watch the Wayland display");

        let mut state = Self {
            start_time: Instant::now(),
            socket_name,
            display_handle: dh,
            loop_signal: event_loop.get_signal(),
            space: Space::default(),
            popups: PopupManager::default(),
            compositor_state,
            xdg_shell_state,
            layer_shell_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            data_control_state,
            viewporter_state,
            pointer_gestures_state,
            swipe: None,
            desktop_hidden: Vec::new(),
            desktops: Default::default(),
            snap_preview: None,
            session_lock_state,
            lock: Default::default(),
            cursor: CursorImageStatus::default_named(),
            toplevel_list,
            minimized: Vec::new(),
            seat,
            needs_redraw: true,
            scene_changed: true,
            next_window_offset: 0,
            focus_before_layer: None,
            xwm: None,
            xwayland_shell_state,
            x11_display: None,
            loop_handle: None,
            screenshots: Vec::new(),
            recorder: None,
            thumbnail_requests: Vec::new(),
            switch_console: None,
            super_alone: false,
            switching: false,
            prefs: crate::prefs::Prefs::load(),
            idle_inhibit_state,
        };
        state.apply_prefs();
        state.write_desktops();
        state
    }

    pub fn keyboard(&self) -> KeyboardHandle<Self> {
        self.seat.get_keyboard().expect("a keyboard is added at start")
    }

    pub fn output(&self) -> Option<Output> {
        self.space.outputs().next().cloned()
    }

    /// The surface under a point, and where that surface starts: layer
    /// surfaces above windows first, then windows, then layers below.
    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let output = self.output()?;
        let output_geo = self.space.output_geometry(&output)?;
        if self.lock.locked {
            // Only the lock screen can be pointed at.
            let surface = self.lock.surface_on(&output)?;
            return Some((surface.clone(), output_geo.loc.to_f64()));
        }
        let layers = layer_map_for_output(&output);

        let in_layer = |layer: Layer| {
            layers
                .layer_under(layer, pos - output_geo.loc.to_f64())
                .and_then(|surface| {
                    let origin = layers.layer_geometry(surface)?.loc + output_geo.loc;
                    surface
                        .surface_under(pos - origin.to_f64(), WindowSurfaceType::ALL)
                        .map(|(s, p)| (s, (p + origin).to_f64()))
                })
        };
        in_layer(Layer::Overlay)
            .or_else(|| in_layer(Layer::Top))
            .or_else(|| {
                self.space.element_under(pos).and_then(|(window, location)| {
                    window
                        .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                        .map(|(s, p)| (s, (p + location).to_f64()))
                })
            })
            .or_else(|| in_layer(Layer::Bottom))
            .or_else(|| in_layer(Layer::Background))
    }

    /// Gives `window` the keyboard and brings it to the front.
    /// Asks for a new frame because something on screen changed.
    pub fn redraw(&mut self) {
        self.needs_redraw = true;
        self.scene_changed = true;
        self.sync_x11_positions();
    }

    /// The surface that has the keyboard, if any.
    pub fn focused_surface(&self) -> Option<WlSurface> {
        self.keyboard().current_focus().and_then(|f| f.surface())
    }

    pub fn focus_window(&mut self, window: Option<&Window>) {
        // Menus and tooltips of X11 apps never take the keyboard.
        if window.is_some_and(crate::windows::is_popup) {
            return;
        }
        if self.lock.locked {
            // New windows wait behind the lock screen.
            if let Some(window) = window {
                self.space.raise_element(window, false);
            }
            self.focus_lock();
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        if let Some(window) = window {
            self.space.raise_element(window, true);
        }
        if let (Some(x11), Some(xwm)) = (window.and_then(|w| w.x11_surface()), self.xwm.as_mut()) {
            let _ = xwm.raise_window(x11);
        }
        for other in self.space.elements() {
            if crate::windows::is_popup(other) {
                continue;
            }
            let active = window.is_some_and(|w| w == other);
            other.set_activated(active);
            if let Some(toplevel) = other.toplevel() {
                toplevel.send_pending_configure();
            }
        }
        let surface = window.and_then(crate::windows::focus_target);
        if self.focus_before_layer.is_some() && surface.is_some() {
            // A panel (Start menu, Alt+Tab) has the keyboard: the window gets
            // it when the panel closes, instead of the one used before.
            self.focus_before_layer = surface;
        } else {
            self.keyboard().set_focus(self, surface, serial);
        }
        self.redraw();
        self.announce_windows();
    }

    /// The window owning `surface`, if any.
    pub fn window_for(&self, surface: &WlSurface) -> Option<Window> {
        self.space
            .elements()
            .find(|w| {
                use smithay::wayland::seat::WaylandFocus;
                w.wl_surface().is_some_and(|s| *s == *surface)
            })
            .cloned()
    }

    pub(crate) fn new_window_position(&mut self, window: &Window) -> Point<i32, Logical> {
        let Some(area) = self.usable_area() else {
            return (0, 0).into();
        };
        let size = window.geometry().size;
        let offset = self.next_window_offset;
        self.next_window_offset = (self.next_window_offset + 32) % 192;
        let x = area.loc.x + ((area.size.w - size.w) / 2).max(0) + offset - 64;
        let y = area.loc.y + ((area.size.h - size.h) / 3).max(0) + offset - 64;
        (x.max(area.loc.x), y.max(area.loc.y)).into()
    }

    /// The part of the screen windows may use: everything except what layer
    /// surfaces such as the taskbar reserve.
    pub fn usable_area(&self) -> Option<Rectangle<i32, Logical>> {
        let output = self.output()?;
        let output_geo = self.space.output_geometry(&output)?;
        let mut zone = layer_map_for_output(&output).non_exclusive_zone();
        zone.loc += output_geo.loc;
        Some(zone)
    }

    /// Keyboard focus for layer surfaces that ask for it, such as the open
    /// Start menu, and back to the window when they go away.
    fn update_layer_focus(&mut self) {
        if self.lock.locked {
            return;
        }
        let Some(output) = self.output() else {
            return;
        };
        let wants_keyboard = {
            let layers = layer_map_for_output(&output);
            let found = layers
                .layers()
                .rev()
                .find(|layer| {
                    layer.can_receive_keyboard_focus()
                        && matches!(layer.layer(), Layer::Top | Layer::Overlay)
                        && layer.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive
                })
                .map(|layer| crate::focus::KeyboardFocus::from(layer.wl_surface().clone()));
            found
        };
        let keyboard = self.keyboard();
        let current = keyboard.current_focus();
        match wants_keyboard {
            Some(surface) if current.as_ref() != Some(&surface) => {
                if self.focus_before_layer.is_none() {
                    self.focus_before_layer = current;
                }
                keyboard.set_focus(self, Some(surface), SERIAL_COUNTER.next_serial());
            }
            None if current
                .as_ref()
                .is_none_or(|focus| !smithay::utils::IsAlive::alive(focus))
                || self.focus_before_layer.is_some() =>
            {
                let back = self
                    .focus_before_layer
                    .take()
                    .filter(smithay::utils::IsAlive::alive);
                let window = back.and_then(|s| s.surface()).and_then(|s| self.window_for(&s));
                let window = window.or_else(|| self.space.elements().last().cloned());
                self.focus_window(window.as_ref());
            }
            _ => {}
        }
    }
}

/// Marks a window that has been given its first position.
pub(crate) struct Placed;

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

impl CompositorHandler for Horizon {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        if let Some(xwayland) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            return &xwayland.compositor_state;
        }
        &client
            .get_data::<ClientState>()
            .expect("every client gets ClientState")
            .compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.redraw();

        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self.window_for(&root) {
                window.on_commit();
                // Titles change often (a browser tab, a document name).
                self.announce_windows();
                let placed = window.user_data().get::<Placed>().is_some();
                if !placed && !window.geometry().size.is_empty() {
                    window.user_data().insert_if_missing(|| Placed);
                    let position = self.new_window_position(&window);
                    self.space.map_element(window, position, true);
                }
            }
        }

        // New windows: send the first configure, then place them once they
        // have a size.
        if let Some(window) = self.window_for(surface) {
            let configured = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .is_some_and(|data| data.lock().unwrap().initial_configure_sent)
            });
            if !configured {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.send_configure();
                }
            }
        }

        resize_grab::handle_commit(&mut self.space, surface);
        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface) {
            if !popup.is_initial_configure_sent() {
                let _ = popup.send_configure();
            }
        }

        // Layer surfaces: arrange them and send their first configure.
        if let Some(output) = self.output() {
            let mut layers = layer_map_for_output(&output);
            if layers
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .is_some()
            {
                let configured = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<LayerSurfaceData>()
                        .is_some_and(|data| data.lock().unwrap().initial_configure_sent)
                });
                layers.arrange();
                if !configured {
                    if let Some(layer) = layers.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL) {
                        layer.layer_surface().send_configure();
                    }
                }
                drop(layers);
                self.update_layer_focus();
            }
        }
    }
}

impl BufferHandler for Horizon {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for Horizon {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl XdgShellHandler for Horizon {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // Placed properly once its first picture arrives and its size is known.
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window.clone(), (0, 0), true);
        self.focus_window(Some(&window));
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let closed = self
            .all_windows()
            .into_iter()
            .find(|w| w.toplevel().is_some_and(|t| t == &surface));
        if let Some(window) = closed {
            self.announce_closed(&window);
        }
        if let Some(window) = self.desktops.find_parked(surface.wl_surface()) {
            self.desktops.forget(&window);
        }
        let next = self.space.elements().last().cloned();
        self.focus_window(next.as_ref());
    }

    fn new_popup(&mut self, surface: PopupSurface, _: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let Some(seat) = Seat::<Self>::from_resource(&seat) else {
            return;
        };
        let wl_surface = surface.wl_surface();
        let Some(start_data) = check_grab(&seat, wl_surface, serial) else {
            return;
        };
        let (Some(pointer), Some(window)) = (seat.get_pointer(), self.window_for(wl_surface)) else {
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
        pointer.set_grab(self, grab, serial, Focus::Clear);
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let Some(seat) = Seat::<Self>::from_resource(&seat) else {
            return;
        };
        let wl_surface = surface.wl_surface();
        let Some(start_data) = check_grab(&seat, wl_surface, serial) else {
            return;
        };
        let (Some(pointer), Some(window)) = (seat.get_pointer(), self.window_for(wl_surface)) else {
            return;
        };
        let Some(location) = self.space.element_location(&window) else {
            return;
        };
        let size = window.geometry().size;
        surface.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Resizing);
        });
        surface.send_pending_configure();
        let grab = ResizeSurfaceGrab::start(start_data, window, edges.into(), Rectangle::new(location, size));
        pointer.set_grab(self, grab, serial, Focus::Clear);
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for(surface.wl_surface()) {
            self.maximize(&window, true);
        }
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for(surface.wl_surface()) {
            self.maximize(&window, false);
        }
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for(surface.wl_surface()) {
            self.minimize(&window);
        }
    }

    fn grab(&mut self, _: PopupSurface, _: wl_seat::WlSeat, _: Serial) {
        // Popup grabs (menus that close on an outside click) come with the
        // input work in the next stage.
    }
}

/// The pointer's click that started a drag, if it belongs to `surface`.
fn check_grab(
    seat: &Seat<Horizon>,
    surface: &WlSurface,
    serial: Serial,
) -> Option<PointerGrabStartData<Horizon>> {
    let pointer = seat.get_pointer()?;
    if !pointer.has_grab(serial) {
        return None;
    }
    let start_data = pointer.grab_start_data()?;
    let (focus, _) = start_data.focus.as_ref()?;
    if !focus.id().same_client_as(&surface.id()) {
        return None;
    }
    Some(start_data)
}

impl Horizon {
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self.window_for(&root) else {
            return;
        };
        let (Some(area), Some(window_geo)) = (self.usable_area(), self.space.element_geometry(&window))
        else {
            return;
        };
        let mut target = area;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}

impl WlrLayerShellHandler for Horizon {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        output: Option<wl_output::WlOutput>,
        _: Layer,
        namespace: String,
    ) {
        let Some(output) = output
            .as_ref()
            .and_then(Output::from_resource)
            .or_else(|| self.output())
        else {
            return;
        };
        let mut layers = layer_map_for_output(&output);
        if let Err(problem) = layers.map_layer(&LayerSurface::new(surface, namespace)) {
            eprintln!("horizon-comp: could not show a panel: {problem}");
        }
        self.redraw();
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            let mut layers = layer_map_for_output(&output);
            let found = layers.layers().find(|l| l.layer_surface() == &surface).cloned();
            if let Some(layer) = found {
                layers.unmap_layer(&layer);
            }
        }
        self.redraw();
        self.update_layer_focus();
    }
}

impl SeatHandler for Horizon {
    type KeyboardFocus = crate::focus::KeyboardFocus;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        self.cursor = image;
        self.redraw();
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&crate::focus::KeyboardFocus>) {
        let client = focused
            .and_then(|f| f.surface())
            .and_then(|s| self.display_handle.get_client(s.id()).ok());
        set_data_device_focus(&self.display_handle, seat, client);
    }
}

impl SelectionHandler for Horizon {
    type SelectionUserData = ();

    // Copy in a Wayland app, paste in an X11 one.
    fn new_selection(
        &mut self,
        target: smithay::wayland::selection::SelectionTarget,
        source: Option<smithay::wayland::selection::SelectionSource>,
        _: Seat<Self>,
    ) {
        if let Some(xwm) = self.xwm.as_mut() {
            let _ = xwm.new_selection(target, source.map(|s| s.mime_types()));
        }
    }

    fn send_selection(
        &mut self,
        target: smithay::wayland::selection::SelectionTarget,
        mime_type: String,
        fd: std::os::unix::io::OwnedFd,
        _: Seat<Self>,
        _: &(),
    ) {
        if let (Some(xwm), Some(handle)) = (self.xwm.as_mut(), self.loop_handle.clone()) {
            let _ = xwm.send_selection(target, mime_type, fd, handle);
        }
    }
}

impl DataControlHandler for Horizon {
    fn data_control_state(&self) -> &DataControlState {
        &self.data_control_state
    }
}

impl DataDeviceHandler for Horizon {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

// The xdg-decoration protocol is not offered: without it, apps draw their
// own title bars, which is what we want until our glass title bars exist
// (stage 3 in docs/COMPOSITOR.md). Offering it and answering "client side"
// made some apps (foot) draw none at all.

impl ClientDndGrabHandler for Horizon {}
impl ServerDndGrabHandler for Horizon {}
impl OutputHandler for Horizon {}

delegate_compositor!(Horizon);
delegate_shm!(Horizon);
delegate_xdg_shell!(Horizon);
delegate_layer_shell!(Horizon);
delegate_seat!(Horizon);
delegate_data_device!(Horizon);
smithay::delegate_data_control!(Horizon);
delegate_output!(Horizon);
delegate_viewporter!(Horizon);
delegate_pointer_gestures!(Horizon);
