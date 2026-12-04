# Roadmap

Each milestone ends with something you can use. Later milestones are less
detailed on purpose; they get planned when they are next.

## Goals set by the project owner

These two shape every milestone below.

1. **Fast on hard drives.** HorizonOS must feel quick on PCs and laptops that
   still boot from a spinning hard disk (HDD), not only on SSDs. Everything we
   write is Rust, and every feature is judged by how much disk it touches.
   See "Performance on hard drives" below and in
   [ARCHITECTURE.md](ARCHITECTURE.md).
2. **Works like Windows.** The desktop follows the layout Windows users
   already know (taskbar at the bottom, Start menu, system tray, windows with
   minimise, maximise and close at the top right), so nobody has to relearn
   their computer. See [DESIGN.md](DESIGN.md).

## M0: Skeleton (this commit)

- [x] Rust workspace, CI (format, lint, tests)
- [x] Design tokens with light, dark and automatic switching
- [x] Config file with safe load and save
- [x] App catalog: discover, search and launch installed apps, find their icons
- [x] Shell preview in the Windows-style layout: taskbar, Start menu, quick settings
- [x] App list cached in one file; first frame drawn from the cache, changes scanned on a background thread
- [x] Session launcher that supervises compositor and shell
- [x] Architecture, design system and roadmap documents

## M1: A real session

Goal: log in to "Horizon" on a real machine and use it.

- [x] Shell surfaces as layer-shell surfaces: taskbar (reserves its space), wallpaper, and an overlay for the Start menu and quick settings
- [x] Software rendering only, with see-through surfaces: about 25 MB of memory instead of about 220 MB
- [x] Session launcher runs compositor and shell together; tested on a headless sway
- [ ] Test on real hardware
- [x] Interim window manager chosen and tested: labwc
- [x] `Win` key opens Start from anywhere
- [x] Restart and Shut down in the Start menu
- [x] Taskbar shows open windows; click to switch, minimise, restore or cycle
- [ ] Windows keyboard shortcuts: `Alt+Tab`, `Win+D` (show desktop), `Win+E` (Files), `Win+L` (lock), `Alt+F4`
- [ ] Tooltips and right-click menus on the taskbar (as popup surfaces)
- [ ] Wallpaper from a user-chosen image
- [ ] Graphical login and lock screen (the system signs in automatically or at a text prompt for now)
- [ ] Full icon-theme support

## M2: Connected to the system

Goal: every control in quick settings is real.

- [x] Wi-Fi and wired network (NetworkManager): on/off, network list, password
- [x] Bluetooth (BlueZ) on/off; pairing through Blueman for now
- [x] Volume and mute (PipeWire)
- [ ] Choosing the sound output device
- [x] Battery level and charging
- [ ] Power profile
- [x] Brightness, restart, shut down
- [ ] Lock and sleep
- [ ] Notifications service and notification list with Do not disturb
- [ ] Start menu power button: lock, sleep, restart, shut down, sign out
- [ ] Auto theme from sunrise and sunset; apps follow the system theme

## M3: Installable

Goal: a bootable USB image that installs HorizonOS.

- [x] Install image built by one script, and on GitHub by a workflow
- [x] Live desktop from the image
- [x] Installer: disk, user, password, computer name; works without internet
- [x] Hard-drive setup: BFQ scheduler, `noatime`, compressed swap in memory
- [x] Wine included for Windows programs
- [x] Tested in emulated BIOS and UEFI PCs with 2 GB: live start, install, start from disk, Shut down, a Windows program through Wine
- [ ] Test on real hardware
- [ ] Graphical installer with language and keyboard choice; install next to Windows
- [x] HorizonOS Update: installed systems update from the public download repository, or from a downloaded update file
- [ ] Boot only the services a desktop needs; preload login files in disk order
- [ ] First-run welcome
- [ ] Settings app: appearance (theme and accent colour), displays, network, sound, power, users
- [ ] Light default apps chosen for 2 GB RAM, including the web browser

## M4: Our own compositor

Goal: window management designed for Horizon rather than borrowed, and
frosted glass. Details in [COMPOSITOR.md](COMPOSITOR.md).

- [x] Stage 1: `horizon-comp` on Smithay: app windows, the shell's layer surfaces, keyboard and mouse, `Win`, `Alt+Tab`, `Alt+F4`
- [x] Stage 1: frosted glass behind the shell's panels (dual Kawase blur, OpenGL ES 2.0)
- [x] Stage 1: runs in a window (development) and off screen with screenshots (tests)
- [x] Stage 2: runs directly on PC hardware (DRM/KMS, libinput, seat management), mouse cursor, several screens
- [x] Stage 2: taskbar window list (`wlr-foreign-toplevel-management`)
- [ ] Stage 2: screenshots for other programs (`wlr-screencopy`), Xwayland
- [x] Touchpad: tap to click, natural scrolling, three- and four-finger swipes, pinch for apps
- [ ] Stage 3: glass window title bars with minimise, maximise and close; dragging, resizing, snapping
- [ ] Stage 3: only redraw what changed; animations; replace labwc in the image
- [ ] Workspaces and an overview
- [ ] Fractional scaling and HiDPI polish

## Glass design

Requested by the project owner: a glass look across the system, like the
reference picture of frosted Windows panels. Details in
[DESIGN.md](DESIGN.md#glass-style-planned).

- [x] Clear glass: see-through taskbar, Start menu, quick settings and Welcome window with a bright edge and sheen
- [x] Glass tints for light and dark themes, checked for text contrast by a test
- [x] Glass on/off switch in quick settings
- [ ] Turn frosted glass off automatically on computers whose graphics cannot keep up
- [x] Frosted glass behind the shell's panels, drawn by `horizon-comp` (M4 stage 1)
- [ ] Frosted glass in the installed system (when `horizon-comp` replaces labwc, M4 stage 3)
- [ ] Glass window title bars, matching the panels (M4)

## M5: Core apps

- [ ] Files, laid out like a familiar file explorer: sidebar with Home, Desktop, Documents, Downloads and drives; address bar; right-click menus
- [ ] Right-click menu on the desktop and taskbar
- [ ] Terminal
- [ ] Text editor
- [ ] Software (install and update apps, system updates)
- [ ] Launcher searches files, settings and actions, not only apps

## M6: Windows-style apps and features

Chosen by the project owner, in this order. Each is a light Rust program
(iced, software rendering, glass style) unless noted.

1. [ ] Public download repository (`Mnh24/horizonos-releases`) for images and updates
2. [x] Lock screen (`Win+L`), Sleep and Sign out in the Start menu
   - [ ] Our own lock and sign-in screens (clock, picture, user list) instead of swaylock
3. [x] Notifications: pop-ups (mako, in HorizonOS style) and a list with Do not disturb in quick settings (`Win+N`)
4. [x] Settings app: Wi-Fi, Bluetooth, sound, brightness, Do not disturb, theme, glass, default apps, password, time zone, updates, about
   - [ ] Display (resolution, scale; needs output management in horizon-comp), accent colour, more users
5. [x] Task View (`Win+Tab`) and an `Alt+Tab` switcher with app icons
   - [ ] Live window previews, three fingers up, virtual desktops
6. [x] Desktop icons, desktop right-click menu, wallpaper choice
7. [x] Clipboard history (`Win+V`), emoji picker (`Win+.`)
   - [ ] Snipping tool (`Win+Shift+S`)
8. [ ] File Explorer: Quick access, This PC, drives, search, copy and move progress
9. [x] App Store (Software): popular apps, search, install and remove from Arch and Flathub; HorizonOS parts are protected
10. [~] Disk manager: GParted and GNOME Disks are included now and cover the list; our own, in one window, is still planned. Complete rather than minimal: partitions (create, delete, resize, move, format, label, flags), mount options, disk health (SMART), speed test, disk images (create, restore, write to USB), secure erase

## Performance on hard drives

A hard drive reads a large file in one go quickly, but every *separate* file
costs a seek of roughly 10 ms. A desktop that opens thousands of small files
at login feels slow on an HDD however fast its code is. Rust keeps CPU and
memory use low; the work below keeps disk use low. It runs alongside the
milestones rather than after them.

**Rules for all our code (from M1)**

- [ ] Nothing reads the disk on the UI thread after the first frame
- [ ] Anything found by scanning many files is cached in one file and only rescanned when its folders change (done for apps and their icons; fonts and settings to follow)
- [ ] One shell process, few helper processes; release builds with link-time optimisation and stripped symbols so there is less to load
- [ ] No background work that touches the disk while the user is active (indexing, thumbnails and update checks run at idle priority)
- [ ] Low memory use, so the 2 GB reference machine does not swap to the hard drive: a memory budget for the idle desktop, checked in CI (the shell is at about 25 MB; compositor and services still to be measured)

**System setup (M3, in the install image)**

- [x] Detect hard drives at install time and mount them with `noatime`
- [x] Compressed RAM swap (zram); no swap on disk
- [x] BFQ I/O scheduler for hard drives
- [ ] A filesystem choice tested on real hard drives (ext4 for now)
- [ ] Boot only the services a desktop needs; start the rest on demand
- [ ] Preload: record which files login reads and read them in disk order on the next boot
- [ ] Updates download and install at idle I/O priority

**Measuring (starts in M1)**

- [ ] A reference test machine: 2 GB RAM, 5400 rpm hard drive
- [ ] CI tracks binary size and the number of files the shell opens at start
- [ ] Targets, to be confirmed on the reference machine: power button to login screen, login to usable desktop, Start menu open, and cold start of each Horizon app

## Decisions made by the project owner

| Question | Decision |
| --- | --- |
| Taskbar alignment | Start button and apps on the left |
| Slowest supported PC | 2 GB RAM with a 5400 rpm hard drive. This is the reference machine for all speed targets. |
| Languages | English first |
| License | All rights reserved: only the project owner publishes HorizonOS (see `LICENSE`) |
| Windows programs | Wine built in, if it does not slow the system (it only uses memory while a Windows program runs) |
| Base distribution | Arch Linux |
| Accent colour | Blue by default; the user can choose another in Settings |
