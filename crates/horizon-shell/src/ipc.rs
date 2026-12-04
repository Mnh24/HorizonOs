//! Commands sent to the running shell from outside, over a Unix socket.
//!
//! The compositor owns global keys such as the Windows key. Its key binding
//! runs `horizon-shell --toggle start`, which connects here and asks the
//! shell that is already running to open or close the Start menu.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::{env, fs, io};

use crate::Panel;

fn socket_path() -> io::Result<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| PathBuf::from(dir).join("horizon-shell.sock"))
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))
}

fn name(panel: Panel) -> &'static str {
    match panel {
        Panel::Start => "start",
        Panel::Quick => "quick",
        Panel::Notifications => "notifications",
        Panel::None | Panel::Notice => "",
    }
}

/// The panel a command line or socket message names.
pub fn parse(word: &str) -> Option<Panel> {
    match word.trim() {
        "start" => Some(Panel::Start),
        "quick" => Some(Panel::Quick),
        "notifications" => Some(Panel::Notifications),
        _ => None,
    }
}

/// Asks the running shell to open or close `panel`.
pub fn send_toggle(panel: Panel) -> io::Result<()> {
    let mut stream = UnixStream::connect(socket_path()?)?;
    writeln!(stream, "{}", name(panel))
}

/// Listens for commands and passes each named panel to `on_toggle`. Returns
/// only if the socket cannot be created or `on_toggle` asks to stop.
pub fn listen(mut on_toggle: impl FnMut(Panel) -> bool) -> io::Result<()> {
    let path = socket_path()?;
    // A socket file left behind by a shell that crashed would block us.
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    for stream in listener.incoming().flatten() {
        let mut line = String::new();
        if BufReader::new(stream).read_line(&mut line).is_err() {
            continue;
        }
        if let Some(panel) = parse(&line) {
            if !on_toggle(panel) {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for panel in [Panel::Start, Panel::Quick] {
            assert_eq!(parse(name(panel)), Some(panel));
        }
        assert_eq!(parse(" start\n"), Some(Panel::Start));
        assert_eq!(parse(""), None);
        assert_eq!(parse("notice"), None);
    }
}
