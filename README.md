# HorizonOS

A modern, simple and clear desktop operating system for PCs and laptops.
HorizonOS is built on Linux, and everything that makes it HorizonOS (the
desktop shell, the session, later the compositor and apps) is written in Rust.

![The HorizonOS desktop in light mode](docs/images/desktop-light.png)

| Launcher (dark) | Quick settings (light) |
| --- | --- |
| ![Launcher](docs/images/launcher-dark.png) | ![Quick settings](docs/images/quick-settings-light.png) |

## Goals

- **Fast, also on hard drives.** Written in Rust and designed to touch the
  disk as little as possible, so it stays quick on PCs that boot from an HDD.
- **Easy because it is familiar.** A Windows-style desktop: taskbar, Start
  menu, system tray and the same keyboard shortcuts.

## Status

This is the first skeleton: the plan, the project structure and a desktop shell
you can run in a window. It is **not a bootable OS yet**.

| Works today | Not yet |
| --- | --- |
| Shell preview: top bar, dock, search-first launcher, quick settings | Running as a real session on top of a compositor |
| Light and dark themes, switching automatically by time of day | Wi-Fi, Bluetooth, volume and brightness controls (they are visual only) |
| Finds, searches and starts the apps installed on your system | Window management, workspaces, notifications |
| Theme choice saved to `~/.config/horizon/config.toml` | Bootable image and installer |
| Session launcher that starts a compositor, then the shell | Horizon's own apps (Files, Settings, Terminal) |

The preview still shows the first layout (top bar and floating dock). The
Windows-style taskbar and Start menu are planned as the first step of the next
milestone.

See [docs/ROADMAP.md](docs/ROADMAP.md) for the order these will be built in.

## Try the shell

You need Rust (stable) and a Linux desktop, X11 or Wayland.

```sh
cargo run -p horizon-shell
```

| Action | How |
| --- | --- |
| Open the launcher | Click **Search** or the grid in the dock, or press `Super` or `Ctrl+Space` |
| Pick an app | Type to filter, `↑` `↓` to move, `Enter` to open |
| Open quick settings | Click the status icons at the top right |
| Change the theme | Quick settings → **Theme** (Auto → Light → Dark) |
| Close a panel | `Esc`, or click outside it |

Useful options while developing: `--mode light|dark|auto` and
`--open launcher|quick` (see `horizon-shell --help`).

## Layout of the repository

| Path | What it is |
| --- | --- |
| `crates/horizon-core` | Design tokens, configuration and the app catalog. No UI or display-server code. |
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
