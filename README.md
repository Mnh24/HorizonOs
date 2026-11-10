# HorizonOS

A modern, simple and clear desktop operating system for PCs and laptops.
HorizonOS is built on Linux, and everything that makes it HorizonOS (the
desktop shell, the session, later the compositor and apps) is written in Rust.

![The HorizonOS desktop with the Start menu open](docs/images/start-menu-light.png)

| Desktop (light) | Quick settings (dark) |
| --- | --- |
| ![Desktop](docs/images/desktop-light.png) | ![Quick settings](docs/images/quick-settings-dark.png) |

## Goals

- **Fast, also on hard drives.** Written in Rust and designed to touch the
  disk as little as possible. The target machine has 2 GB RAM and a 5400 rpm
  hard drive.
- **Easy because it is familiar.** A Windows-style desktop: taskbar, Start
  menu, system tray and the same keyboard shortcuts.

## Status

This is the first skeleton: the plan, the project structure and a desktop shell
you can run in a window. It is **not a bootable OS yet**.

| Works today | Not yet |
| --- | --- |
| Shell preview: taskbar, Start menu with search, quick settings | Running as a real session on top of a compositor |
| Light and dark themes, switching automatically by time of day | Wi-Fi, Bluetooth, volume and brightness controls (they are visual only) |
| Finds, searches and starts the apps installed on your system | Window management, running apps in the taskbar, notifications |
| App list cached in one file, so start-up does not rescan the disk | Power menu (lock, sleep, shut down) |
| Theme choice saved to `~/.config/horizon/config.toml` | Bootable image and installer |
| Session launcher that starts a compositor, then the shell | Horizon's own apps (Files, Settings, Terminal) |

See [docs/ROADMAP.md](docs/ROADMAP.md) for the order these will be built in.

## Try the shell

You need Rust (stable) and a Linux desktop, X11 or Wayland.

```sh
cargo run -p horizon-shell
```

| Action | How |
| --- | --- |
| Open the Start menu | Click the Start button or **Search** in the taskbar, or press the `Win` key or `Ctrl+Space` |
| Pick an app | Type to filter, `↑` `↓` to move, `Enter` to open |
| Open quick settings | Click the status icons at the bottom right |
| Change the theme | Quick settings → **Theme** (Auto → Light → Dark) |
| Close a panel | `Esc`, or click outside it |

Useful options while developing: `--mode light|dark|auto` and
`--open start|quick` (see `horizon-shell --help`).

## Layout of the repository

| Path | What it is |
| --- | --- |
| `crates/horizon-core` | Design tokens, configuration, and the app catalog with its cache. No UI or display-server code. |
| `crates/horizon-shell` | The desktop shell, built with [iced](https://iced.rs). |
| `crates/horizon-session` | Starts the compositor, then the shell, and keeps the shell running. |
| `distro/` | Session entry and package list for the future install image. |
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
