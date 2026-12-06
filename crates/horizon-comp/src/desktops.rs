//! Virtual desktops, as on Windows: Win+Ctrl+D makes a new one,
//! Win+Ctrl+Left and Right switch, Win+Ctrl+F4 closes the current one, and
//! Task View lists them.
//!
//! Only the windows of the current desktop are on screen and in the
//! taskbar; the others are kept aside ("parked") with where they were.
//! The shell learns the desktops from `$XDG_RUNTIME_DIR/horizon-desktops`:
//! the current one's number (from 0) on the first line, then one name per
//! line.

use std::env;
use std::path::PathBuf;

use smithay::desktop::Window;
use smithay::utils::{Logical, Point};

use crate::state::Horizon;

/// At most this many desktops, to keep the Task View row readable.
pub const MAX_DESKTOPS: usize = 8;

struct Parked {
    window: Window,
    desktop: usize,
    location: Point<i32, Logical>,
    minimized: bool,
}

pub struct Desktops {
    pub current: usize,
    pub names: Vec<String>,
    parked: Vec<Parked>,
}

impl Default for Desktops {
    fn default() -> Self {
        Self {
            current: 0,
            names: vec![default_name(0)],
            parked: Vec::new(),
        }
    }
}

fn default_name(index: usize) -> String {
    format!("Desktop {}", index + 1)
}

impl Desktops {
    /// A window closed while on another desktop.
    pub fn forget(&mut self, window: &Window) {
        self.parked.retain(|p| &p.window != window);
    }

    pub fn find_parked(
        &self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> Option<Window> {
        self.parked
            .iter()
            .find(|p| p.window.toplevel().is_some_and(|t| t.wl_surface() == surface))
            .map(|p| p.window.clone())
    }

    /// An X11 window put aside on another desktop.
    pub fn find_parked_x11(&self, surface: &smithay::xwayland::X11Surface) -> Option<Window> {
        self.parked
            .iter()
            .find(|p| p.window.x11_surface() == Some(surface))
            .map(|p| p.window.clone())
    }
}

impl Horizon {
    /// Puts `window` aside on desktop `desktop`.
    fn park(&mut self, window: &Window, desktop: usize) {
        let minimized = self.minimized.contains(window);
        let location = if minimized {
            self.minimized_location(window)
        } else {
            self.space.element_location(window)
        }
        .unwrap_or_default();
        self.forget_handles(window);
        self.space.unmap_elem(window);
        self.minimized.retain(|w| w != window);
        self.desktops.parked.push(Parked {
            window: window.clone(),
            desktop,
            location,
            minimized,
        });
    }

    /// Shows desktop `to`.
    pub fn switch_desktop(&mut self, to: usize) {
        if to >= self.desktops.names.len() || to == self.desktops.current {
            return;
        }
        self.park_all(self.desktops.current);
        self.bring_in(to);
    }

    /// Puts every window of the current desktop aside on `desktop`.
    fn park_all(&mut self, desktop: usize) {
        self.desktop_hidden.clear();
        // Back to front, so the order is kept when they come back.
        let shown: Vec<Window> = self.space.elements().cloned().collect();
        let minimized = self.minimized.clone();
        for window in shown.iter().chain(minimized.iter()) {
            self.park(window, desktop);
        }
    }

    /// Makes `to` the current desktop and shows its windows.
    fn bring_in(&mut self, to: usize) {
        self.desktops.current = to;
        let (coming, staying): (Vec<Parked>, Vec<Parked>) = std::mem::take(&mut self.desktops.parked)
            .into_iter()
            .partition(|p| p.desktop == to);
        self.desktops.parked = staying;
        for parked in coming {
            if parked.minimized {
                self.set_minimized_location(&parked.window, parked.location);
                self.minimized.push(parked.window);
            } else {
                self.space.map_element(parked.window, parked.location, false);
            }
        }
        let front = self.space.elements().last().cloned();
        self.focus_window(front.as_ref());
        self.announce_windows();
        self.write_desktops();
        self.redraw();
    }

    /// Win+Ctrl+D: a new desktop, shown at once.
    pub fn new_desktop(&mut self) {
        if self.desktops.names.len() >= MAX_DESKTOPS {
            return;
        }
        let index = self.desktops.names.len();
        self.desktops.names.push(default_name(index));
        self.switch_desktop(index);
    }

    /// Win+Ctrl+F4: closes the current desktop; its windows move to the
    /// one before it (or after it, for the first), as on Windows.
    pub fn close_desktop(&mut self) {
        if self.desktops.names.len() < 2 {
            return;
        }
        let closing = self.desktops.current;
        // Numbers before the closed desktop is removed.
        let neighbour = if closing == 0 { 1 } else { closing - 1 };
        self.park_all(neighbour);
        self.desktops.names.remove(closing);
        for parked in &mut self.desktops.parked {
            if parked.desktop > closing {
                parked.desktop -= 1;
            }
        }
        for (index, name) in self.desktops.names.iter_mut().enumerate() {
            let numbered = name
                .strip_prefix("Desktop ")
                .is_some_and(|n| n.parse::<usize>().is_ok());
            if numbered {
                *name = default_name(index);
            }
        }
        let target = if closing == 0 { 0 } else { closing - 1 };
        self.bring_in(target);
    }

    /// Win+Ctrl+Shift+Left and Right: moves the active window to the
    /// desktop next to this one.
    pub fn move_window_to_desktop(&mut self, window: &Window, to: usize) {
        if to >= self.desktops.names.len() || to == self.desktops.current {
            return;
        }
        self.park(window, to);
        let front = self.space.elements().last().cloned();
        self.focus_window(front.as_ref());
        self.announce_windows();
        self.redraw();
    }

    /// The desktop before or after this one, if there is one.
    pub fn desktop_beside(&self, forward: bool) -> Option<usize> {
        let current = self.desktops.current;
        if forward {
            (current + 1 < self.desktops.names.len()).then_some(current + 1)
        } else {
            current.checked_sub(1)
        }
    }

    pub fn rename_desktop(&mut self, index: usize, name: &str) {
        let name = name.trim();
        if let Some(slot) = self.desktops.names.get_mut(index) {
            *slot = if name.is_empty() {
                default_name(index)
            } else {
                name.chars().take(40).collect()
            };
            self.write_desktops();
        }
    }

    /// Tells the shell which desktops there are.
    pub fn write_desktops(&self) {
        let Some(dir) = env::var_os("XDG_RUNTIME_DIR") else {
            return;
        };
        let mut text = format!("{}\n", self.desktops.current);
        for name in &self.desktops.names {
            text.push_str(&name.replace('\n', " "));
            text.push('\n');
        }
        let _ = horizon_core::write_atomic(&PathBuf::from(dir).join("horizon-desktops"), &text);
    }
}
