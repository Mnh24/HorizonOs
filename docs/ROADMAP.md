# Roadmap

Each milestone ends with something you can use. Later milestones are less
detailed on purpose; they get planned when they are next.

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

- [ ] Verify the interim compositor (`cosmic-comp`) runs standalone with our shell; choose another if not
- [ ] Shell surfaces as layer-shell surfaces (bar, dock, launcher, quick settings)
- [ ] Dock shows running apps and focuses or starts them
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
- [ ] Auto theme from sunrise and sunset; apps follow the system theme

## M3: Installable

Goal: a bootable USB image that installs HorizonOS.

- [ ] Packages for the Horizon crates
- [ ] `archiso` profile and reproducible image build in CI
- [ ] Login and lock screens in the Horizon design
- [ ] Installer (disk, user, language, keyboard)
- [ ] First-run welcome
- [ ] Settings app: appearance, displays, network, sound, power, users

## M4: Our own compositor

Goal: window management designed for Horizon rather than borrowed.

- [ ] `horizon-comp` on Smithay: windows, input, multi-monitor, Xwayland
- [ ] Window decorations, snapping and tiling by keyboard and drag
- [ ] Workspaces and an overview
- [ ] Animations, blur and shadows drawn by the compositor
- [ ] Fractional scaling and HiDPI polish

## M5: Core apps

- [ ] Files
- [ ] Terminal
- [ ] Text editor
- [ ] Software (install and update apps, system updates)
- [ ] Launcher searches files, settings and actions, not only apps

## Open questions for the project owner

1. **License.** GPL-3.0 (changes must stay open) or MIT/Apache-2.0 (most permissive)?
2. **Base distribution.** Arch Linux is proposed. Fedora (or an immutable base) is the main alternative if stability matters more than freshness.
3. **Languages.** Which languages must the UI support first? Right-to-left languages such as Arabic affect layout and should be planned early.
4. **Accent colour.** Blue is the default. Should users be able to choose their own?
