//! Starts a HorizonOS session: the compositor first, then the shell.
//!
//! A login manager runs this through `distro/horizon.desktop`. The session
//! lasts as long as the compositor does; the shell is restarted if it crashes
//! so that a shell bug never costs the user their open windows.

mod reminders;

use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The window manager used until `horizon-comp` exists. See `docs/ROADMAP.md`.
/// The compositors to try, in order, separated by `;`: our own (frosted
/// glass), then labwc if ours cannot start on this computer.
const DEFAULT_COMPOSITORS: &str = "horizon-comp; labwc -C /usr/share/horizon/labwc";
/// The classic desktop, chosen in the Welcome window.
const CLASSIC_COMPOSITOR: &str = "labwc -C /usr/share/horizon/labwc";

/// Whether the user chose the classic desktop (see `Desktop` in the config).
fn classic_desktop() -> bool {
    horizon_core::config::Config::default_path()
        .and_then(|path| horizon_core::config::Config::load(&path).ok())
        .is_some_and(|config| config.desktop.classic)
}
const DEFAULT_SHELL: &str = "horizon-shell --session";
/// Started once, after the shell. It exits at once if the user turned it off.
const DEFAULT_WELCOME: &str = "horizon-welcome --startup";
/// Locks the screen whenever the computer is about to sleep (lid closed,
/// Start menu > Sleep). Runs for the whole session.
const LOCK_ON_SLEEP: &[&str] = &["horizon-lock", "--on-sleep"];
/// Asks for the user's password when an app needs to change the system
/// (GParted, Disks, mounting a drive in Files). Without it those just fail.
const PASSWORD_AGENT: &str = "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1";
/// Shows apps' notifications (configured in /etc/xdg/mako/config).
const NOTIFICATIONS: &[&str] = &["horizon-notifications"];
/// Keeps what is copied for the clipboard history (Win+V).
const CLIPBOARD_HISTORY: &[&str] = &["wl-paste", "--watch", "cliphist", "-max-items", "100", "store"];

/// Generous on purpose: on an old PC with a cold hard drive, loading the
/// window manager and the graphics drivers alone can take over 15 seconds.
const SOCKET_TIMEOUT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(100);
/// A shell that dies this soon after starting counts as a failed start.
const QUICK_EXIT: Duration = Duration::from_secs(5);
const MAX_FAILED_STARTS: u32 = 3;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(problem) => {
            eprintln!("horizon-session: {problem}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or("XDG_RUNTIME_DIR is not set; start the session from a login manager")?;
    let compositors = compositors_from_env()?;
    let shell_command = command_from_env("HORIZON_SHELL", DEFAULT_SHELL)?;

    env::set_var("XDG_CURRENT_DESKTOP", "Horizon");
    env::set_var("XDG_SESSION_DESKTOP", "horizon");
    env::set_var("XDG_SESSION_TYPE", "wayland");
    // Keyboard languages for the classic window manager and older (X11)
    // apps; horizon-comp reads them from the settings itself.
    let config = horizon_core::config::Config::default_path()
        .and_then(|path| horizon_core::config::Config::load(&path).ok())
        .unwrap_or_default();
    // Settings > Accessibility > Text size, for GTK and Qt apps.
    let text_size = config.appearance.text_size.clamp(1.0, 2.0);
    if text_size > 1.0 {
        env::set_var("GDK_DPI_SCALE", format!("{text_size}"));
        env::set_var("QT_SCALE_FACTOR", format!("{text_size}"));
    }
    let keyboard = config.keyboard;
    let (layouts, variants) = keyboard.xkb_names();
    env::set_var("XKB_DEFAULT_LAYOUT", layouts);
    env::set_var("XKB_DEFAULT_VARIANT", variants);
    env::set_var(
        "XKB_DEFAULT_OPTIONS",
        horizon_core::config::KEYBOARD_SWITCH_OPTIONS,
    );

    // Try each compositor until one is ready for programs.
    let mut started = None;
    let mut problems = Vec::new();
    for command in &compositors {
        let sockets_before = wayland_sockets(&runtime_dir);
        let mut compositor = match spawn(command) {
            Ok(compositor) => compositor,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        match wait_for_socket(&runtime_dir, &sockets_before, &mut compositor) {
            Ok(socket) => {
                started = Some((compositor, socket));
                break;
            }
            Err(problem) => {
                eprintln!("horizon-session: {}: {problem}; trying the next one", command[0]);
                problems.push(format!("{}: {problem}", command[0]));
                let _ = compositor.kill();
                let _ = compositor.wait();
            }
        }
    }
    let Some((mut compositor, socket)) = started else {
        return Err(format!("no compositor could start ({})", problems.join("; ")));
    };
    env::set_var("WAYLAND_DISPLAY", &socket);
    // horizon-comp runs XWayland for X11 apps (Wine, Steam) and says its
    // display number in a file. Other compositors set DISPLAY themselves.
    if let Some(display) = x11_display(&runtime_dir) {
        env::set_var("DISPLAY", display);
    }
    // Programs started by D-Bus and systemd (notifications, file pickers)
    // need to know which display to use.
    let _ = Command::new("dbus-update-activation-environment")
        .args([
            "--systemd",
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_TYPE",
        ])
        .status();

    let notifications: Vec<String> = NOTIFICATIONS.iter().map(|s| s.to_string()).collect();
    let mut notifications = spawn(&notifications).ok();
    let mut agent = spawn(&[PASSWORD_AGENT.to_string()]).ok();
    let clipboard_history: Vec<String> = CLIPBOARD_HISTORY.iter().map(|s| s.to_string()).collect();
    let mut clipboard_history = spawn(&clipboard_history).ok();
    let mut shell = spawn(&shell_command).ok();
    if shell.is_none() {
        eprintln!("horizon-session: could not start the shell; the session continues without it");
    }
    // HORIZON_WELCOME="" turns the Welcome window off for this session.
    let welcome = env::var("HORIZON_WELCOME").unwrap_or_else(|_| DEFAULT_WELCOME.to_string());
    let welcome = split_command(&welcome);
    if !welcome.is_empty() {
        // Not supervised: the user closes it when they are done.
        let _ = spawn(&welcome);
    }
    let lock_command: Vec<String> = LOCK_ON_SLEEP.iter().map(|s| s.to_string()).collect();
    // In its own process group, so its helpers end with it.
    let lock_on_sleep = {
        use std::os::unix::process::CommandExt;
        Command::new(&lock_command[0])
            .args(&lock_command[1..])
            .process_group(0)
            .spawn()
            .ok()
    };
    // Settings > Apps > Startup apps.
    // Through sh, which understands the quoting of desktop files, and in
    // the background so the app is not left as our child when it exits.
    for command in horizon_core::startup::commands() {
        let _ = Command::new("sh")
            .args(["-c", &format!("{command} >/dev/null 2>&1 &")])
            .status();
    }
    reminders::start();
    let mut shell_started = Instant::now();
    let mut failed_starts = 0;

    let status = loop {
        if let Some(status) = compositor.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let shell_exited = match shell.as_mut() {
            Some(child) => child.try_wait().ok().flatten().is_some(),
            None => false,
        };
        if shell_exited {
            failed_starts = if shell_started.elapsed() < QUICK_EXIT {
                failed_starts + 1
            } else {
                0
            };
            shell = if failed_starts < MAX_FAILED_STARTS {
                shell_started = Instant::now();
                spawn(&shell_command).ok()
            } else {
                eprintln!("horizon-session: the shell keeps failing to start; giving up on it");
                None
            };
        }
        sleep(POLL);
    };

    if let Some(mut shell) = shell {
        let _ = shell.kill();
        let _ = shell.wait();
    }
    for child in [notifications.take(), agent.take(), clipboard_history.take()]
        .into_iter()
        .flatten()
    {
        let mut child = child;
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(mut helper) = lock_on_sleep {
        let group = format!("-{}", helper.id());
        let _ = Command::new("kill").args(["-TERM", "--", &group]).status();
        let _ = helper.wait();
    }
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The compositors to try, from `HORIZON_COMPOSITOR` (one or more commands
/// separated by `;`) or the defaults.
fn compositors_from_env() -> Result<Vec<Vec<String>>, String> {
    let line = env::var("HORIZON_COMPOSITOR").unwrap_or_else(|_| {
        if classic_desktop() {
            CLASSIC_COMPOSITOR.to_string()
        } else {
            DEFAULT_COMPOSITORS.to_string()
        }
    });
    let commands = split_alternatives(&line);
    if commands.is_empty() {
        return Err("HORIZON_COMPOSITOR is set but empty".into());
    }
    Ok(commands)
}

/// `$XDG_RUNTIME_DIR/horizon-x11-display`, written by horizon-comp when
/// it starts XWayland; waits a moment for it.
fn x11_display(runtime_dir: &std::path::Path) -> Option<String> {
    let file = runtime_dir.join("horizon-x11-display");
    for _ in 0..20 {
        if let Ok(text) = std::fs::read_to_string(&file) {
            let display = text.trim().to_string();
            if display.starts_with(':') {
                return Some(display);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

fn split_alternatives(line: &str) -> Vec<Vec<String>> {
    line.split(';')
        .map(split_command)
        .filter(|c| !c.is_empty())
        .collect()
}

/// Reads a command line from `variable`, falling back to `default`. Arguments
/// are separated by whitespace; there is no quoting.
fn command_from_env(variable: &str, default: &str) -> Result<Vec<String>, String> {
    let line = env::var(variable).unwrap_or_else(|_| default.to_string());
    let command = split_command(&line);
    if command.is_empty() {
        return Err(format!("{variable} is set but empty"));
    }
    Ok(command)
}

fn split_command(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

fn spawn(command: &[String]) -> Result<Child, String> {
    let (program, args) = command.split_first().ok_or("empty command")?;
    Command::new(program)
        .args(args)
        .spawn()
        .map_err(|e| format!("could not start '{program}': {e}"))
}

/// The names of the Wayland sockets (`wayland-0`, `wayland-1`, ...) in `dir`.
fn wayland_sockets(dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return BTreeSet::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_wayland_socket_name(name))
        .collect()
}

fn is_wayland_socket_name(name: &str) -> bool {
    name.strip_prefix("wayland-")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Waits for the compositor to create its socket, which is how we know it is
/// ready for clients, and returns the socket's name.
fn wait_for_socket(dir: &Path, before: &BTreeSet<String>, compositor: &mut Child) -> Result<String, String> {
    let deadline = Instant::now() + SOCKET_TIMEOUT;
    loop {
        if let Some(socket) = wayland_sockets(dir).difference(before).next() {
            return Ok(socket.clone());
        }
        if let Ok(Some(status)) = compositor.try_wait() {
            return Err(format!("the compositor exited before it was ready ({status})"));
        }
        if Instant::now() >= deadline {
            return Err("the compositor did not create a Wayland socket in time".to_string());
        }
        sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_socket_names() {
        assert!(is_wayland_socket_name("wayland-0"));
        assert!(is_wayland_socket_name("wayland-12"));
        assert!(!is_wayland_socket_name("wayland-0.lock"));
        assert!(!is_wayland_socket_name("wayland-"));
        assert!(!is_wayland_socket_name("pipewire-0"));
    }

    #[test]
    fn splits_alternatives() {
        let commands = split_alternatives("horizon-comp; labwc -C /usr/share/horizon/labwc ;;");
        assert_eq!(
            commands,
            [
                vec!["horizon-comp".to_string()],
                ["labwc", "-C", "/usr/share/horizon/labwc"]
                    .map(String::from)
                    .to_vec()
            ]
        );
        assert!(split_alternatives(" ; ").is_empty());
    }

    #[test]
    fn splits_commands() {
        assert_eq!(split_command("  cosmic-comp  --flag "), ["cosmic-comp", "--flag"]);
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn lists_only_sockets() {
        let dir = env::temp_dir().join(format!("horizon-session-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["wayland-1", "wayland-1.lock", "bus"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(wayland_sockets(&dir), BTreeSet::from(["wayland-1".to_string()]));
        assert!(wayland_sockets(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
