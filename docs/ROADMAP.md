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
- [x] Shell preview: bar, dock, launcher, quick settings
- [x] Session launcher that supervises compositor and shell
- [x] Architecture, design system and roadmap documents

## M1: A real session

Goal: log in to "Horizon" on a real machine and use it.

- [ ] Rebuild the shell in the Windows-style layout: bottom taskbar with Start button, search box, pinned apps, system tray and clock; Start menu with search, pinned apps and all apps (replaces the top bar and dock of the M0 preview)
- [ ] Shell start never waits for the disk: draw the first frame from a small cache of the app list, scan for changes in the background
- [ ] Verify the interim compositor (`cosmic-comp`) runs standalone with our shell; choose another if not
- [ ] Shell surfaces as layer-shell surfaces (bar, dock, launcher, quick settings)
- [ ] Taskbar shows running apps and focuses or starts them
- [ ] Windows keyboard shortcuts: `Win` (Start), `Alt+Tab`, `Win+D` (show desktop), `Win+E` (Files), `Win+L` (lock), `Alt+F4`
- [ ] Wallpaper surface, with a user-chosen image
- [ ] Session entry installed and tested with a login manager (greetd)
- [ ] Full icon-theme support

## M2: Connected to the system

Goal: every control in quick settings is real.

- [ ] Wi-Fi and wired network (NetworkManager)
- [ ] Bluetooth (BlueZ)
- [ ] Volume and output device (PipeWire)
- [ ] Battery and power profile (UPower)
- [ ] Brightness, lock, sleep, restart, shut down (logind)
- [ ] Notifications service and notification list with Do not disturb
- [ ] Start menu power button: lock, sleep, restart, shut down, sign out
- [ ] Auto theme from sunrise and sunset; apps follow the system theme

## M3: Installable

Goal: a bootable USB image that installs HorizonOS.

- [ ] Packages for the Horizon crates
- [ ] `archiso` profile and reproducible image build in CI
- [ ] Login and lock screens in the Horizon design
- [ ] Installer (disk, user, language, keyboard)
- [ ] Hard-drive setup in the image: see "Performance on hard drives"
- [ ] First-run welcome
- [ ] Settings app: appearance, displays, network, sound, power, users

## M4: Our own compositor

Goal: window management designed for Horizon rather than borrowed.

- [ ] `horizon-comp` on Smithay: windows, input, multi-monitor, Xwayland
- [ ] Window title bars with minimise, maximise and close at the top right
- [ ] Snapping by drag to screen edges and by `Win+Arrow`
- [ ] Workspaces and an overview
- [ ] Animations, blur and shadows drawn by the compositor
- [ ] Fractional scaling and HiDPI polish

## M5: Core apps

- [ ] Files, laid out like a familiar file explorer: sidebar with Home, Desktop, Documents, Downloads and drives; address bar; right-click menus
- [ ] Right-click menu on the desktop and taskbar
- [ ] Terminal
- [ ] Text editor
- [ ] Software (install and update apps, system updates)
- [ ] Launcher searches files, settings and actions, not only apps

## Performance on hard drives

A hard drive reads a large file in one go quickly, but every *separate* file
costs a seek of roughly 10 ms. A desktop that opens thousands of small files
at login feels slow on an HDD however fast its code is. Rust keeps CPU and
memory use low; the work below keeps disk use low. It runs alongside the
milestones rather than after them.

**Rules for all our code (from M1)**

- [ ] Nothing reads the disk on the UI thread after the first frame
- [ ] Anything found by scanning many files (apps, icons, fonts, settings) is cached in one file and only rescanned when its folders change
- [ ] One shell process, few helper processes; release builds with link-time optimisation and stripped symbols so there is less to load
- [ ] No background work that touches the disk while the user is active (indexing, thumbnails and update checks run at idle priority)
- [ ] Low memory use, so machines with little RAM do not swap to the hard drive

**System setup (M3, in the install image)**

- [ ] Detect rotational disks at install time and apply the HDD profile
- [ ] Compressed RAM swap (zram) before any swap on disk
- [ ] I/O scheduler tuned for hard drives (BFQ), `noatime`-style mount options, a filesystem choice tested on HDDs
- [ ] Boot only the services a desktop needs; start the rest on demand
- [ ] Preload: record which files login reads and read them in disk order on the next boot
- [ ] Updates download and install at idle I/O priority

**Measuring (starts in M1)**

- [ ] A reference test machine with a 5400 rpm hard drive
- [ ] CI tracks binary size and the number of files the shell opens at start
- [ ] Targets, to be confirmed on the reference machine: power button to login screen, login to usable desktop, Start menu open, and cold start of each Horizon app

## Open questions for the project owner

1. **License.** GPL-3.0 (changes must stay open) or MIT/Apache-2.0 (most permissive)?
2. **Base distribution.** Arch Linux is proposed. Fedora (or an immutable base) is the main alternative if stability matters more than freshness.
3. **Languages.** Which languages must the UI support first? Right-to-left languages such as Arabic affect layout and should be planned early.
4. **Accent colour.** Blue is the default. Should users be able to choose their own?
5. **Slowest machine to support.** Which PC should HorizonOS still feel fast on (RAM size, processor age, hard-drive speed)? That machine becomes the reference for the performance targets.
6. **Taskbar alignment.** Start button and apps on the left (Windows 10 and earlier) or centred (Windows 11)? Left is planned.
