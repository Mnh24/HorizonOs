//! The control socket, `$XDG_RUNTIME_DIR/horizon-comp.sock`.
//!
//! One command per connection, one line each:
//!
//! - `screenshot <path>`: save the next frame as a PNG file. The answer,
//!   `ok` or `error: ...`, comes once the file is written.
//! - `quit`: end the session (Start menu > Sign out).
//! - `next-layout`: switch to the next keyboard language (the taskbar's
//!   language button).
//! - `show-desktop`: the taskbar's show-desktop button (press again to
//!   bring the windows back).
//! - `desktop N`, `new-desktop`, `close-desktop`, `rename-desktop N NAME`:
//!   virtual desktops (Task View).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::{env, fs};

use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{EventLoop, Interest, Mode, PostAction};

use crate::state::Horizon;

pub fn socket_path() -> Result<PathBuf, String> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| PathBuf::from(dir).join("horizon-comp.sock"))
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_string())
}

pub fn listen(event_loop: &EventLoop<Horizon>) -> Result<(), String> {
    let path = socket_path()?;
    // Left behind if an earlier run crashed.
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    event_loop
        .handle()
        .insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            |_, listener, state| {
                while let Ok((stream, _)) = listener.accept() {
                    handle(state, stream);
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn handle(state: &mut Horizon, stream: UnixStream) {
    let _ = stream.set_nonblocking(false);
    let mut line = String::new();
    if BufReader::new(&stream).read_line(&mut line).is_err() {
        return;
    }
    let mut reply = stream;
    match line.trim().split_once(' ') {
        Some(("screenshot", path)) if !path.is_empty() => {
            state.screenshots.push((PathBuf::from(path), Some(reply)));
            state.redraw();
        }
        Some(("desktop", number)) => {
            if let Ok(number) = number.trim().parse() {
                state.switch_desktop(number);
            }
            let _ = writeln!(reply, "ok");
        }
        Some(("rename-desktop", rest)) => {
            if let Some((number, name)) = rest.split_once(' ') {
                if let Ok(number) = number.parse() {
                    state.rename_desktop(number, name);
                }
            }
            let _ = writeln!(reply, "ok");
        }
        None if line.trim() == "new-desktop" => {
            state.new_desktop();
            let _ = writeln!(reply, "ok");
        }
        None if line.trim() == "close-desktop" => {
            state.close_desktop();
            let _ = writeln!(reply, "ok");
        }
        None if line.trim() == "show-desktop" => {
            state.shortcut(crate::input::Shortcut::ShowDesktop);
            let _ = writeln!(reply, "ok");
        }
        None if line.trim() == "thumbnails" => state.request_thumbnails(reply),
        None if line.trim() == "record" => {
            state.toggle_recording();
            let _ = writeln!(reply, "ok");
        }
        None if line.trim() == "record-stop" => {
            state.stop_recording();
            let _ = writeln!(reply, "ok");
        }
        None if line.trim() == "next-layout" => {
            state.next_layout();
            let _ = writeln!(reply, "ok");
        }
        None if line.trim() == "quit" => {
            let _ = writeln!(reply, "ok");
            state.loop_signal.stop();
        }
        _ => {
            let _ = writeln!(reply, "error: unknown command");
        }
    }
}

/// `horizon-comp --quit`: ends the running session.
pub fn quit() -> Result<(), String> {
    send("quit")
}

/// Sends one command, e.g. `horizon-comp --next-layout`.
pub fn send(command: &str) -> Result<(), String> {
    let mut stream =
        UnixStream::connect(socket_path()?).map_err(|e| format!("is horizon-comp running? {e}"))?;
    writeln!(stream, "{command}").map_err(|e| e.to_string())
}

/// `horizon-comp --screenshot PATH`: asks the running compositor for a
/// screenshot and waits for it.
pub fn screenshot(path: &str) -> Result<(), String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut stream =
        UnixStream::connect(socket_path()?).map_err(|e| format!("is horizon-comp running? {e}"))?;
    writeln!(stream, "screenshot {}", path.display()).map_err(|e| e.to_string())?;
    let mut answer = String::new();
    BufReader::new(stream)
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    match answer.trim() {
        "ok" => Ok(()),
        other => Err(other.to_string()),
    }
}
