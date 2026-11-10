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

The desktop shell runs as a real session on a Wayland compositor, next to
your app windows. It is **not a bootable OS yet**: there is no install image,
and it has only been tested on a headless test compositor, not on real hardware.

| Works today | Not yet |
| --- | --- |
| Session mode: taskbar, wallpaper, Start menu and quick settings as real desktop surfaces; windows stop above the taskbar | Tested on real hardware and with the planned compositor |
| Start menu: search, pinned apps, all apps; starts installed apps | Running apps in the taskbar, window buttons, `Win` key in session mode |
| Light and dark themes, switching automatically by time of day | Wi-Fi, Bluetooth, volume and brightness controls (they are visual only) |
| App list cached in one file, so start-up does not rescan the disk | Power menu (lock, sleep, shut down), notifications |
| Low memory: the shell uses about 25 MB (35 MB with the Start menu open) | Bootable image and installer |
| Session launcher that starts the compositor and the shell, and restarts the shell if it crashes | Horizon's own apps (Files, Settings, Terminal) |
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
| `crates/horizon-session` | Starts the compositor, then the shell, and keeps the shell running. |
| `distro/` | Session entry and package list for the future install image. |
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
