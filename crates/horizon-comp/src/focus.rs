//! What has the keyboard: a Wayland surface (an app, the shell, the lock
//! screen) or an X11 window run by XWayland (Wine, Steam and other older
//! apps). An X11 window must also be told by the X window manager that it
//! has the focus, which giving the keyboard to its surface alone does not.

use std::borrow::Cow;

use smithay::backend::input::KeyState;
use smithay::input::keyboard::{KeyboardTarget, KeysymHandle, ModifiersState};
use smithay::input::Seat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Serial};
use smithay::wayland::seat::WaylandFocus;
use smithay::xwayland::X11Surface;

use crate::state::Horizon;

#[derive(Debug, Clone, PartialEq)]
pub enum KeyboardFocus {
    Surface(WlSurface),
    X11(X11Surface),
}

impl From<WlSurface> for KeyboardFocus {
    fn from(surface: WlSurface) -> Self {
        KeyboardFocus::Surface(surface)
    }
}

impl KeyboardFocus {
    /// The Wayland surface behind it (an X11 window's once XWayland made one).
    pub fn surface(&self) -> Option<WlSurface> {
        match self {
            KeyboardFocus::Surface(surface) => Some(surface.clone()),
            KeyboardFocus::X11(window) => window.wl_surface(),
        }
    }
}

impl IsAlive for KeyboardFocus {
    fn alive(&self) -> bool {
        match self {
            KeyboardFocus::Surface(surface) => surface.alive(),
            KeyboardFocus::X11(window) => window.alive(),
        }
    }
}

impl WaylandFocus for KeyboardFocus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        self.surface().map(Cow::Owned)
    }
}

impl KeyboardTarget<Horizon> for KeyboardFocus {
    fn enter(&self, seat: &Seat<Horizon>, data: &mut Horizon, keys: Vec<KeysymHandle<'_>>, serial: Serial) {
        match self {
            KeyboardFocus::Surface(s) => KeyboardTarget::enter(s, seat, data, keys, serial),
            KeyboardFocus::X11(w) => KeyboardTarget::enter(w, seat, data, keys, serial),
        }
    }

    fn leave(&self, seat: &Seat<Horizon>, data: &mut Horizon, serial: Serial) {
        match self {
            KeyboardFocus::Surface(s) => KeyboardTarget::leave(s, seat, data, serial),
            KeyboardFocus::X11(w) => KeyboardTarget::leave(w, seat, data, serial),
        }
    }

    fn key(
        &self,
        seat: &Seat<Horizon>,
        data: &mut Horizon,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: u32,
    ) {
        match self {
            KeyboardFocus::Surface(s) => KeyboardTarget::key(s, seat, data, key, state, serial, time),
            KeyboardFocus::X11(w) => KeyboardTarget::key(w, seat, data, key, state, serial, time),
        }
    }

    fn modifiers(&self, seat: &Seat<Horizon>, data: &mut Horizon, modifiers: ModifiersState, serial: Serial) {
        match self {
            KeyboardFocus::Surface(s) => KeyboardTarget::modifiers(s, seat, data, modifiers, serial),
            KeyboardFocus::X11(w) => KeyboardTarget::modifiers(w, seat, data, modifiers, serial),
        }
    }
}
