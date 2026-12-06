//! horizon-comp: the HorizonOS compositor.
//!
//! It shows app windows and the HorizonOS shell, and draws frosted glass
//! behind the shell's panels. See `docs/COMPOSITOR.md` for what works so far.

mod backend;
mod blur;
mod control;
mod cursor;
mod desktops;
mod focus;
mod gestures;
mod grabs;
mod hardware;
mod input;
mod lock;
mod prefs;
mod recorder;
mod render;
mod state;
mod thumbnails;
mod windows;
mod xwayland;

use std::process::{Command, Stdio};

const USAGE: &str = "\
horizon-comp: the HorizonOS compositor (early version)

Usage:
  horizon-comp [--window | --headless WIDTHxHEIGHT] [-- COMMAND...]
  horizon-comp [-- COMMAND...]     (from a text console: use the screens)
  horizon-comp --screenshot FILE.png
  horizon-comp --quit

  --window        Run in a window on the current desktop (the default when
                  a desktop is running; otherwise the PC's screens are used)
  --headless WxH  Run with no screen at all, for tests; see the picture
                  with --screenshot
  --screenshot    Save what the running compositor shows as a PNG file
  --quit          End the running session (sign out)
  --next-layout   Switch the running session to the next keyboard language
  --send COMMAND  Send a control command, e.g. --send \"desktop 1\" (see control.rs)
  -- COMMAND      Start COMMAND once ready, for example: -- horizon-shell --session

Set HORIZON_BLUR=0 to turn frosted glass off.
";

/// The commands programs started from here should see.
static ENVIRONMENT: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();

/// Starts `command` (run by `sh`) as a program of this desktop.
pub fn spawn(command: &str) {
    let mut process = Command::new("sh");
    process.args(["-c", command]).stdin(Stdio::null());
    for (key, value) in ENVIRONMENT.get().into_iter().flatten() {
        process.env(key, value);
    }
    if let Err(problem) = process.spawn() {
        eprintln!("horizon-comp: could not start '{command}': {problem}");
    }
}

/// The local date and time, for file names: `2026-11-10 18-30-05`.
pub fn timestamp() -> String {
    let output = Command::new("date").arg("+%Y-%m-%d %H-%M-%S").output();
    output
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            secs.to_string()
        })
}

enum Backend {
    Window,
    Headless(i32, i32),
    Hardware,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut backend = None;
    let mut command: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return;
            }
            "--screenshot" => {
                let Some(path) = args.next() else {
                    fail("--screenshot needs a file name");
                };
                if let Err(problem) = control::screenshot(&path) {
                    fail(&problem);
                }
                return;
            }
            "--next-layout" => {
                if let Err(problem) = control::send("next-layout") {
                    fail(&problem);
                }
                return;
            }
            "--send" => {
                let Some(command) = args.next() else {
                    fail("--send needs a command");
                };
                if let Err(problem) = control::send(&command) {
                    fail(&problem);
                }
                return;
            }
            "--quit" => {
                if let Err(problem) = control::quit() {
                    fail(&problem);
                }
                return;
            }
            "--window" => backend = Some(Backend::Window),
            "--headless" => {
                let size = args.next().unwrap_or_default();
                let parsed = size
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h): &(i32, i32)| w > 0 && h > 0);
                let Some((w, h)) = parsed else {
                    fail("--headless needs a size such as 1280x800");
                };
                backend = Some(Backend::Headless(w, h));
            }
            "--" => command = args.by_ref().collect(),
            other => fail(&format!("unknown option '{other}'")),
        }
    }
    let on_desktop = std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
    let backend = match backend {
        Some(backend) => backend,
        None if on_desktop => Backend::Window,
        // Started from a login, with no desktop around: use the screen.
        None => Backend::Hardware,
    };

    let command = command.join(" ");
    let after_start = move |state: &state::Horizon, blur: bool| {
        let mut env = vec![
            (
                "WAYLAND_DISPLAY".to_string(),
                state.socket_name.to_string_lossy().into_owned(),
            ),
            ("XDG_SESSION_TYPE".to_string(), "wayland".to_string()),
        ];
        // X11 apps (Wine, Steam) find XWayland here.
        if let Some(number) = state.x11_display {
            env.push(("DISPLAY".to_string(), format!(":{number}")));
        }
        // Tells the shell its glass is frosted, so it can be more see-through.
        if blur {
            env.push(("HORIZON_FROSTED".to_string(), "1".to_string()));
        }
        let _ = ENVIRONMENT.set(env);
        // Programs started by the session rather than by us (the shell)
        // look for this file instead of the variable.
        if let Some(marker) = frosted_marker() {
            if blur {
                let _ = std::fs::write(&marker, "");
            } else {
                let _ = std::fs::remove_file(&marker);
            }
        }
        eprintln!(
            "horizon-comp: ready on {} (frosted glass {})",
            state.socket_name.to_string_lossy(),
            if blur { "on" } else { "off" }
        );
        if !command.is_empty() {
            spawn(&command);
        }
    };

    let result = match backend {
        Backend::Window => backend::windowed(after_start),
        Backend::Headless(w, h) => backend::headless((w, h), after_start),
        Backend::Hardware => hardware::run(after_start),
    };
    if let Some(marker) = frosted_marker() {
        let _ = std::fs::remove_file(marker);
    }
    xwayland::stopped();
    if let Err(problem) = result {
        fail(&problem);
    }
}

/// `$XDG_RUNTIME_DIR/horizon-frosted`: exists while frosted glass is on.
fn frosted_marker() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| std::path::PathBuf::from(dir).join("horizon-frosted"))
}

fn fail(problem: &str) -> ! {
    eprintln!("horizon-comp: {problem}");
    std::process::exit(1);
}
