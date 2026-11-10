# Architecture

## The stack

HorizonOS does not write its own kernel. It takes the Linux kernel and the
standard Linux plumbing, and builds its own desktop on top in Rust.

| Layer | Component | Written by us? |
| --- | --- | --- |
| Apps | Files, Settings, Terminal, Software | Yes, in Rust (later milestones) |
| Shell | `horizon-shell`: taskbar, Start menu, quick settings, notifications | Yes, in Rust |
| Session | `horizon-session`: starts and supervises the desktop | Yes, in Rust |
| Window manager | Draws windows and handles input (Wayland compositor) | labwc for now (third-party, written in C); later our own `horizon-comp` in Rust |
| Windows programs | Wine | No, third-party |
| System services | NetworkManager, BlueZ, PipeWire, UPower, systemd, greetd | No, standard Linux components |
| Kernel and drivers | Linux, Mesa, firmware | No |
| Base distribution | Packages, updates, installer image | Arch Linux as the base (see Decisions) |

Reusing the kernel and system services is what makes real hardware (Wi-Fi,
GPUs, laptops' sleep and battery) and existing Linux apps work from day one.

## Crates

```
horizon-core      tokens, config, app catalog + cache (no UI dependencies)
     ▲
horizon-shell     the desktop UI                     (iced)
horizon-session   starts compositor, then the shell  (std only)
```

- **`horizon-core`** holds everything two components must agree on: the design
  tokens (`theme`), the user's configuration (`config`), how installed apps
  are found, searched and started (`apps`), and the cached list of them
  (`catalog`). It is plain Rust with unit tests.
- **`horizon-shell`** follows the Elm architecture that iced uses: one `Shell`
  state, a `Message` enum, an `update` function and views. `view.rs` has one
  function per surface (`taskbar`, `start_menu`, `quick_settings`).
- **`horizon-session`** is what the login manager runs. It starts the
  compositor, waits for its Wayland socket, starts the shell, restarts the shell
  if it crashes, and ends the session when the compositor exits. The compositor
  and shell commands can be overridden with `HORIZON_COMPOSITOR` and
  `HORIZON_SHELL`.

## Session mode and preview mode

The shell runs in two modes that share all state and views.

**Session mode** (`horizon-shell --session`, what `horizon-session` starts) is
the real desktop. Each piece is its own Wayland
[layer-shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1)
surface, placed by the compositor:

| Surface | Layer | Notes |
| --- | --- | --- |
| Taskbar | Top, anchored to the bottom edge | Reserves 48 px, so windows never cover it |
| Wallpaper | Background, full screen | |
| Panel layer | Overlay, fills the screen above the taskbar | Created when the Start menu or quick settings opens, removed when it closes. See-through except for the panel, and a click on the see-through part closes the panel. Takes the keyboard while open. |

**Preview mode** (the default) draws the same views in one ordinary window so
the shell can be developed on any Linux desktop.

Tested on headless sway and labwc with simulated pointer and keyboard, and in
the install image on an emulated PC: windows stop above the taskbar, the Start
menu opens over windows, typing searches, Enter starts the app, and Escape or
a click outside closes the menu. It has not been run on real hardware yet.

The **Windows key** belongs to the window manager, not to the shell. labwc's
key binding runs `horizon-shell --toggle start`, which sends a one-word
message over a Unix socket (`$XDG_RUNTIME_DIR/horizon-shell.sock`) to the
running shell.

## Rendering

The shell renders in software (iced's tiny-skia renderer) and does not load
the GPU renderer at all. The GPU renderer pulls in graphics driver libraries;
on the test machine that cost about 220 MB of memory and a 22 MB binary,
against about 25 MB and 14 MB in software. For a taskbar and a menu that
redraw only when something changes, that is the right trade on a 2 GB machine
with a hard drive. Smooth window animations are the compositor's job, and it
will use the GPU.

Software-rendered Wayland buffers have no alpha channel in the upstream
`softbuffer` library, which would make the panel layer an opaque black
rectangle. `vendor/softbuffer` carries a one-line change that keeps alpha.

## Talking to the system

The shell will reach system services over D-Bus, each behind a small Rust
module with the same shape (current state + a stream of changes + actions):

| Feature | Service |
| --- | --- |
| Wi-Fi, wired network | NetworkManager |
| Bluetooth | BlueZ |
| Volume, audio devices | PipeWire (WirePlumber) |
| Battery, power profiles | UPower, power-profiles-daemon |
| Brightness, lock, sleep, shut down | systemd-logind |
| Notifications | The shell itself implements `org.freedesktop.Notifications` |

None of this is connected yet. The quick-settings switches are visual only and
the panel says so.

## Fast on hard drives

HorizonOS must feel quick on machines that boot from a spinning hard drive.
Rust gives us fast code and low memory use, but on an HDD the limit is the
disk: each separate small file costs a seek of roughly 10 ms, so a thousand
small reads at login is ten seconds of waiting however fast the code is. The
architecture is therefore built around touching the disk as little as possible.

| Rule | How |
| --- | --- |
| The first frame never waits for the disk | The shell draws from a small cache, then checks for changes on a background thread |
| Scan once, cache in one file | The app list, icon locations and similar lookups are saved to a single file under `~/.cache/horizon/` and reused until their folders change |
| Little to load | One shell process, statically linked Rust binaries, link-time optimisation, stripped symbols |
| The UI thread does no disk I/O | File work happens on background threads and reports back with messages |
| Stay out of swap | The reference machine has 2 GB RAM, so memory is budgeted as strictly as disk: low idle use, compressed RAM swap (zram) before disk swap, light default apps |
| Quiet when the user is busy | Indexing, thumbnails and updates run at idle I/O priority |
| Tuned system image | HDD detected at install; hard-drive I/O scheduler and mount options; only needed services at boot; login files preloaded in disk order |

Measured in the installed system on an emulated PC with 2 GB of memory: 360 MB
in use with the desktop and a terminal open, 1.6 GB available, compressed swap
(zram) and the BFQ scheduler active, 3.4 GB of disk used.

The first two rules are in place for the app list. In this development
container (9 apps) the cache cut the shell's start-up file lookups for apps and
icons from 249 to 7; the saving grows with the number of installed apps. It has
not been timed on a real hard drive yet.

Speed is measured, not assumed: a reference machine with a 5400 rpm drive, and
CI checks on binary size and on how many files the shell opens at start. The
task list is under "Performance on hard drives" in [ROADMAP.md](ROADMAP.md).

## Decisions

| Decision | Choice | Why | Status |
| --- | --- | --- | --- |
| Kernel | Linux | Hardware and app support | Decided by the project owner |
| Language | Rust | Memory safety and speed for a long-running desktop | Decided by the project owner |
| Desktop layout | Windows-style: taskbar with Start on the left, Start menu, system tray | Familiar to most PC users, nothing to relearn | Decided by the project owner |
| Performance target | Fast on a PC with 2 GB RAM and a 5400 rpm hard drive | Old and low-cost PCs are the audience | Decided by the project owner |
| Display protocol | Wayland only | Modern, secure, what all current toolkits target; X11 apps run through Xwayland | Proposed |
| UI toolkit | iced, software renderer only | Pure Rust; software rendering keeps the shell at about 25 MB | In use |
| Interim window manager | labwc | Very light, gives Windows-style floating windows with title-bar buttons and edge snapping, supports the surfaces our shell needs, and is in Arch's repository. It is written in C; `cosmic-comp` (Rust) was the earlier candidate but is heavier and was never tested | In use, tested in the install image |
| Windows programs | Wine, built into the image | Requested by the project owner. It costs about 600 MB of disk and nothing while no Windows program runs | In use; not every Windows program works |
| Own compositor | `horizon-comp` on [Smithay](https://github.com/Smithay/smithay) | Full control over window management and animations | Planned for M4 |
| Base distribution | Arch Linux | Rolling releases give laptops recent kernels and drivers; `archiso` makes image building simple | Decided by the project owner |
| License | All rights reserved; only the project owner publishes | The owner's choice. Third-party parts (Linux, Rust libraries) keep their own licenses, which must be followed when shipping an image | Decided by the project owner |
| Language of the UI | English first | The owner's choice | Decided by the project owner |
| Accent colour | Blue by default, user can choose | Familiar from Windows | Decided by the project owner |
