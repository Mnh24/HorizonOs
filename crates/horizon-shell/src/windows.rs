//! The open windows, for the taskbar.
//!
//! The window manager announces every app window (a "toplevel") through the
//! `wlr-foreign-toplevel-management` Wayland protocol, with its title, app id
//! and whether it is active or minimised, and accepts requests to activate,
//! or minimise it. A thread follows that protocol and hands the shell a
//! fresh list after every change.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};

use rustix::event::{poll, PollFd, PollFlags};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1 as Handle},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1 as Manager},
};

/// One app window, as the taskbar shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// Stable for as long as the window is open.
    pub id: u32,
    pub title: String,
    /// What the app calls itself, usually its desktop file name, e.g. `firefox`.
    pub app_id: String,
    pub active: bool,
    pub minimized: bool,
}

/// Something the taskbar asks of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Bring it to the front (restoring it if minimised) and give it the keyboard.
    Activate(u32),
    Minimize(u32),
    Close(u32),
}

/// How requests reach the protocol thread: the request itself, plus a byte on
/// a socket that wakes the thread from waiting on the window manager.
struct Requests {
    sender: mpsc::Sender<Request>,
    wake: UnixStream,
}

static REQUESTS: OnceLock<Mutex<Requests>> = OnceLock::new();

/// Sends `request` to the window manager. Does nothing if window tracking is
/// not running (for example in preview mode).
pub fn request(request: Request) {
    if let Some(requests) = REQUESTS.get() {
        if let Ok(mut requests) = requests.lock() {
            if requests.sender.send(request).is_ok() {
                let _ = requests.wake.write_all(&[1]);
            }
        }
    }
}

/// Follows the open windows until the connection ends, calling `on_change`
/// with the whole list after every change. Returns an error if the window
/// manager does not support the protocol.
pub fn follow(mut on_change: impl FnMut(Vec<Window>) -> bool) -> Result<(), String> {
    let connection = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let mut queue = connection.new_event_queue();
    let qh = queue.handle();
    connection.display().get_registry(&qh, ());

    let mut state = State::default();
    queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
    if state.manager.is_none() {
        return Err("the window manager does not list its windows".into());
    }

    let (sender, receiver) = mpsc::channel();
    let (wake, mut woken) = UnixStream::pair().map_err(|e| e.to_string())?;
    let _ = REQUESTS.set(Mutex::new(Requests { sender, wake }));

    loop {
        queue.dispatch_pending(&mut state).map_err(|e| e.to_string())?;
        if state.changed {
            state.changed = false;
            if !on_change(state.windows()) {
                return Ok(());
            }
        }
        for request in receiver.try_iter() {
            state.perform(request);
        }
        queue.flush().map_err(|e| e.to_string())?;

        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let (wayland_ready, wake_ready) = {
            let wayland = guard.connection_fd();
            let mut fds = [
                PollFd::new(&wayland, PollFlags::IN),
                PollFd::new(&woken, PollFlags::IN),
            ];
            match poll(&mut fds, None) {
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => continue,
                Err(e) => return Err(e.to_string()),
            }
            (!fds[0].revents().is_empty(), !fds[1].revents().is_empty())
        };
        if wayland_ready {
            guard.read().map_err(|e| e.to_string())?;
        } else {
            drop(guard);
        }
        if wake_ready {
            let mut buffer = [0u8; 64];
            let _ = woken.read(&mut buffer);
        }
    }
}

#[derive(Default)]
struct State {
    manager: Option<Manager>,
    seat: Option<wl_seat::WlSeat>,
    /// Windows by protocol id. A window's details arrive in pieces and count
    /// once the window manager sends `done`.
    windows: BTreeMap<u32, (Handle, Window, bool)>,
    changed: bool,
}

impl State {
    fn windows(&self) -> Vec<Window> {
        self.windows
            .values()
            .filter(|(_, _, complete)| *complete)
            .map(|(_, window, _)| window.clone())
            .collect()
    }

    fn perform(&self, request: Request) {
        let id = match request {
            Request::Activate(id) | Request::Minimize(id) | Request::Close(id) => id,
        };
        let Some((handle, _, _)) = self.windows.get(&id) else {
            return;
        };
        match request {
            Request::Activate(_) => {
                if let Some(seat) = &self.seat {
                    handle.unset_minimized();
                    handle.activate(seat);
                }
            }
            Request::Minimize(_) => handle.set_minimized(),
            Request::Close(_) => handle.close(),
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "zwlr_foreign_toplevel_manager_v1" => {
                    state.manager = Some(registry.bind(name, version.min(3), qh, ()));
                }
                "wl_seat" if state.seat.is_none() => {
                    state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<Manager, ()> for State {
    fn event(
        state: &mut Self,
        _: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            let id = toplevel.id().protocol_id();
            let window = Window {
                id,
                title: String::new(),
                app_id: String::new(),
                active: false,
                minimized: false,
            };
            state.windows.insert(id, (toplevel, window, false));
        }
    }

    event_created_child!(State, Manager, [
        manager::EVT_TOPLEVEL_OPCODE => (Handle, ()),
    ]);
}

impl Dispatch<Handle, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &Handle,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = proxy.id().protocol_id();
        if let handle::Event::Closed = event {
            if let Some((handle, _, complete)) = state.windows.remove(&id) {
                handle.destroy();
                state.changed |= complete;
            }
            return;
        }
        let Some((_, window, complete)) = state.windows.get_mut(&id) else {
            return;
        };
        match event {
            handle::Event::Title { title } => window.title = title,
            handle::Event::AppId { app_id } => window.app_id = app_id,
            handle::Event::State { state: flags } => {
                let flags = parse_states(&flags);
                window.active = flags.contains(&STATE_ACTIVATED);
                window.minimized = flags.contains(&STATE_MINIMIZED);
            }
            handle::Event::Done => {
                *complete = true;
                state.changed = true;
            }
            _ => {}
        }
    }
}

const STATE_MINIMIZED: u32 = 1;
const STATE_ACTIVATED: u32 = 2;

/// The protocol sends a window's states as an array of 32-bit numbers.
fn parse_states(bytes: &[u8]) -> Vec<u32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().map(|chunk| u32::from_ne_bytes(*chunk)).collect()
}

/// Whether a window with this app id belongs to the app with this desktop
/// file id and name. App ids are not always the desktop file name: Firefox
/// reports `firefox`, Thunar `thunar` but its file is `thunar.desktop`, and
/// many apps use reverse-domain ids such as `org.xfce.mousepad`.
pub fn belongs_to(app_id: &str, desktop_id: &str, name: &str) -> bool {
    if app_id.is_empty() {
        return false;
    }
    let app_id = app_id.to_lowercase();
    let desktop_id = desktop_id.to_lowercase();
    let last = |id: &str| id.rsplit('.').next().unwrap_or(id).to_string();
    app_id == desktop_id || last(&app_id) == last(&desktop_id) || app_id == name.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_read_from_the_array() {
        let bytes: Vec<u8> = [STATE_ACTIVATED, 0]
            .iter()
            .flat_map(|s| s.to_ne_bytes())
            .collect();
        assert_eq!(parse_states(&bytes), [STATE_ACTIVATED, 0]);
        assert!(parse_states(&[1, 2, 3]).is_empty());
    }

    #[test]
    fn windows_are_matched_to_apps() {
        assert!(belongs_to("firefox", "firefox", "Firefox"));
        assert!(belongs_to("org.xfce.mousepad", "org.xfce.mousepad", "Mousepad"));
        assert!(belongs_to("mousepad", "org.xfce.mousepad", "Mousepad"));
        assert!(belongs_to("foot", "foot", "Foot"));
        assert!(belongs_to("Thunar", "thunar", "Thunar File Manager"));
        assert!(!belongs_to("foot", "footclient", "Foot Client"));
        assert!(!belongs_to("", "firefox", "Firefox"));
    }
}
