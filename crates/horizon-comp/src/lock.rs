//! The lock screen, through the `ext-session-lock` protocol.
//!
//! `horizon-lock` (Win+L, Start menu > Lock, and before sleep) starts a lock
//! program. While the session is locked, only its surfaces are drawn and only
//! they get the keyboard and pointer: windows, the taskbar and the desktop's
//! shortcuts are out of reach. If the lock program crashes, the screen stays
//! locked (blank) and Win+L starts it again, so a crash never unlocks.

use smithay::delegate_session_lock;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};

use crate::state::Horizon;

/// Whether the session is locked, and the lock program's surfaces.
#[derive(Default)]
pub struct Lock {
    pub locked: bool,
    /// One per screen.
    pub surfaces: Vec<(Output, LockSurface)>,
}

impl Lock {
    /// The lock surface shown on `output`.
    pub fn surface_on(&self, output: &Output) -> Option<&WlSurface> {
        self.surfaces
            .iter()
            .find(|(o, s)| o == output && s.alive())
            .map(|(_, s)| s.wl_surface())
    }

    /// Whether a lock program is showing something; when it is not (it
    /// crashed), Win+L may start a new one.
    pub fn has_program(&self) -> bool {
        self.surfaces.iter().any(|(_, s)| s.alive())
    }
}

impl Horizon {
    /// Gives the keyboard to the lock screen.
    pub fn focus_lock(&mut self) {
        let surface = self
            .output()
            .and_then(|output| self.lock.surface_on(&output).cloned());
        self.keyboard()
            .set_focus(self, surface, SERIAL_COUNTER.next_serial());
        self.needs_redraw = true;
    }
}

impl SessionLockHandler for Horizon {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        self.lock.locked = true;
        self.lock.surfaces.clear();
        self.swipe = None;
        // Nothing of the desktop may keep the keyboard or the pointer.
        self.keyboard()
            .set_focus(self, None, SERIAL_COUNTER.next_serial());
        if let Some(pointer) = self.seat.get_pointer() {
            let location = pointer.current_location();
            pointer.motion(
                self,
                None,
                &smithay::input::pointer::MotionEvent {
                    location,
                    serial: SERIAL_COUNTER.next_serial(),
                    time: self.start_time.elapsed().as_millis() as u32,
                },
            );
            pointer.frame(self);
        }
        self.needs_redraw = true;
        // From here on, frames show only the lock screen (or nothing).
        confirmation.lock();
    }

    fn unlock(&mut self) {
        self.lock = Lock::default();
        let window = self.space.elements().last().cloned();
        self.focus_window(window.as_ref());
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        let Some(output) = Output::from_resource(&output) else {
            return;
        };
        if let Some(geometry) = self.space.output_geometry(&output) {
            surface.with_pending_state(|state| {
                state.size = Some((geometry.size.w as u32, geometry.size.h as u32).into());
            });
        }
        surface.send_configure();
        self.lock.surfaces.retain(|(o, s)| o != &output && s.alive());
        self.lock.surfaces.push((output, surface));
        self.focus_lock();
    }
}

delegate_session_lock!(Horizon);
