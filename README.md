# HorizonOS

A modern, simple and clear desktop operating system for PCs and laptops.
HorizonOS is built on Linux, and everything that makes it HorizonOS (the
desktop shell, the session, later the compositor and apps) is written in Rust.

![HorizonOS running as a desktop session: Start menu search above an app window](docs/images/session-search-light.png)

| Start menu (dark) | Quick settings (dark) |
| --- | --- |
| ![Start menu](docs/images/session-start-dark.png) | ![Quick settings](docs/images/quick-settings-dark.png) |

## Goals

- **Fast, also on hard drives.** Written in Rust and designed to touch the
  disk as little as possible. The target machine has 2 GB RAM and a 5400 rpm
  hard drive.
- **Easy because it is familiar.** A Windows-style desktop: taskbar, Start
  menu, system tray and the same keyboard shortcuts.

## Status

HorizonOS can be built into an install image (`.iso`), started from it, and
installed to a disk. This has been tested in an emulated PC with 2 GB of
memory and a hard disk, not yet on real hardware. See
**[docs/INSTALL.md](docs/INSTALL.md)** for how to install it in a virtual
machine or on a PC.

| Works today | Not yet |
| --- | --- |
| Install image with a live desktop and an installer (BIOS and UEFI); the installed system starts straight to the desktop | Tested on real hardware |
| Desktop: taskbar with open windows (click to switch, minimise and restore), wallpaper, Start menu (search, pinned, all apps, Restart, Shut down), quick settings, Welcome window | Graphical login screen; right-click menus |
| Windows-style windows: title bar with minimise, maximise and close; `Win` key, `Alt+Tab`, `Win+Arrow` snapping | Pairing Bluetooth devices from quick settings (opens a separate app for now) |
| Quick settings: Wi-Fi on/off and choosing a network with its password, Bluetooth on/off, volume and mute, screen brightness, battery level | |
| Light and dark themes, switching automatically by time of day; see-through glass panels (can be turned off) | Notifications, lock, sleep |
| Tuned for 2 GB and hard drives: about 360 MB of memory in use at the desktop, compressed swap in memory, hard-drive I/O scheduler, cached app list | Horizon's own apps (Files, Settings, Terminal); the image ships Thunar and Foot for now |
| Windows programs through Wine (many work, not all; Notepad tested) | A browser lighter than Firefox for 2 GB machines |
| Preview mode: the same desktop in an ordinary window, for development | |

See [docs/ROADMAP.md](docs/ROADMAP.md) for the order these will be built in.

## Try the shell

You need Rust (stable) and the `libxkbcommon` development package
(`libxkbcommon-dev` on Debian and Ubuntu, `libxkbcommon` on Arch).

**Preview in a window** (any Linux desktop, X11 or Wayland):

```sh
cargo run -p horizon-shell
```

**As a real session** (needs a Wayland compositor that supports layer-shell,
for example sway, started from a text console):

```sh
cargo build --release
PATH="$PWD/target/release:$PATH" HORIZON_COMPOSITOR=sway horizon-session
```

| Action | How |
| --- | --- |
| Open the Start menu | Click the Start button or **Search** in the taskbar. In preview mode also the `Win` key or `Ctrl+Space`. |
| Pick an app | Type to filter, `↑` `↓` to move, `Enter` to open |
| Open quick settings | Click the status icons at the bottom right |
| Change the theme | Quick settings → **Theme** (Auto → Light → Dark) |
| Close a panel | `Esc`, or click outside it |

Useful options: `--session`, `--mode light|dark|auto` and
`--open start|quick` (see `horizon-shell --help`).

## Layout of the repository

| Path | What it is |
| --- | --- |
| `crates/horizon-core` | Design tokens, configuration, and the app catalog with its cache. No UI or display-server code. |
| `crates/horizon-shell` | The desktop shell, built with [iced](https://iced.rs). |
| `crates/horizon-comp` | Our own compositor, with frosted glass. Early: runs in a window or off screen; see [docs/COMPOSITOR.md](docs/COMPOSITOR.md). |
| `crates/horizon-welcome` | The Welcome window. |
| `crates/horizon-session` | Starts the compositor, then the shell, and keeps the shell running. |
| `distro/` | Everything for the install image: build script, package list, installer, window-manager settings. |
| `vendor/` | Third-party code with a small change we need; see `vendor/README.md`. |
| `docs/` | [Architecture](docs/ARCHITECTURE.md), [design system](docs/DESIGN.md), [roadmap](docs/ROADMAP.md). |

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same three commands on every push.

## License

All rights reserved. Only the project owner may publish or distribute
HorizonOS. See [LICENSE](LICENSE).
