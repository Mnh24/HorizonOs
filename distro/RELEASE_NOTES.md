HorizonOS is a simple, Windows-style desktop for PCs and laptops, built on
Linux, with the desktop written in Rust. It is tuned to stay quick on PCs with
2 GB of memory and a hard drive.

**This is an early version.** Try it in a virtual machine first. The installer
can put HorizonOS next to Windows; back up your files before installing.

## Download

- `horizonos-update-x86_64.tar.gz`: the update for computers that already
  run HorizonOS (see "Updating" below). Your files and settings are kept.
- `horizonos-<date>-x86_64.iso` (about 1.8 GB): the live and install image. Start a PC or
  virtual machine from it to try HorizonOS without changing anything, then
  choose **Install HorizonOS** to put it on the disk.
- `SHA256SUMS`: to check the download. On Linux or macOS run
  `sha256sum -c SHA256SUMS` in the download folder; on Windows,
  `certutil -hashfile horizonos-<date>-x86_64.iso SHA256` and compare.

## How to install

The full guide, with pictures, is
[docs/INSTALL.md](https://github.com/mnh24/horizonos/blob/v0.4.0/docs/INSTALL.md).

**Virtual machine (VirtualBox)**

1. New machine: type *Linux*, version *Arch Linux (64-bit)*, ISO image: the
   downloaded file; 2048 MB memory or more, 2 processors, a new 20 GB disk.
   In *Settings > System*, tick **Enable EFI**.
2. Start it. The desktop appears with the Welcome window.
3. In Welcome (or the Start menu), choose **Install HorizonOS**. Choose the
   disk or the unallocated space, make your account, and press **Install**.
4. When it says "HorizonOS is installed", remove the ISO
   (*Devices > Optical drives*) and press **Restart now**.

**Real PC**

1. Back up your files. To keep Windows, first make room for HorizonOS
   (at least 12 GB, 30 GB or more is better): in Windows open *Disk
   Management*, right-click the C: partition, **Shrink Volume**. Or delete a
   partition you do not need in the installer.
2. Write the ISO to a USB stick of 4 GB or more with
   [Rufus](https://rufus.ie) (choose *DD image* mode if asked) or
   [balenaEtcher](https://etcher.balena.io).
3. Plug it in, switch the PC on and press the boot-menu key (often `F12`,
   `F9`, `F11` or `Esc`), and choose the USB stick. Turn **Secure Boot** off
   in the firmware settings if the stick does not appear.
4. Continue from step 2 of the virtual machine steps. In the installer,
   click the **Unallocated space** and press **Next**: Windows is kept.
5. From then on, when the PC starts, a menu lets you choose **HorizonOS**
   or **Windows Boot Manager**.

## Updating a computer that runs HorizonOS

Your documents, pictures, downloads and settings are kept: an update only
replaces HorizonOS's own programs.

**From 0.1.0** (once): download `horizonos-update-x86_64.tar.gz` from this
page, open *Foot* (the terminal) and run:

```sh
cd ~/Downloads
tar -xzf horizonos-update-x86_64.tar.gz
sudo horizonos-update/install.sh
```

Type your password, then restart.

**From 0.1.1 on:** no USB stick needed. Open the Start menu and choose
**HorizonOS Update**: it shows your version and the newest one; press
**Install**, type your password and watch the progress, then **Restart
now**. A downloaded update file in *Downloads* is listed in the same window.

New features in 0.2.x need a few Arch packages (swaylock, mako, flatpak,
GParted, GNOME Disks). The update installs them when the computer is online;
if it was offline, run HorizonOS Update again later.

## New in 0.4.0

Windows-style tools for getting work done, keeping the computer quick, and
keeping files safe. Everything below works; nothing is a mock-up.

**Desktop**
- **Drag a window to an edge to snap it**: the left or right half, or a
  quarter in a corner, with a see-through preview of where it will go. Drag it
  away to get its old size back. `Win+Up`/`Win+Down` on a snapped half makes
  it a quarter.
- **Virtual desktops**: the **Task View** button on the taskbar (or `Win+Tab`)
  shows your desktops; **New desktop** adds one. `Win+Ctrl+D` new,
  `Win+Ctrl+Left/Right` switch, `Win+Ctrl+F4` close (its windows move to the
  next one), `Win+Ctrl+Shift+Left/Right` moves the window.
- **Show desktop** strip at the far right of the taskbar.
- **Task View shows a picture of each window**, not just its icon.
- **Screen recorder**: `Win+Alt+R` (or *Record screen* in Start) starts and
  stops it; a red **Stop** button shows on the taskbar meanwhile. Videos go
  to Videos → Screen recordings (MP4). Sound is not recorded.
- **Accent colour**: eight colours in Settings → Personalisation.

**Settings**
- **Performance**: three desktop looks (*Ultra lightweight*: no glass or
  effects; *Balanced*; *Premium visual*: more see-through glass), the power
  mode, memory and compressed memory in use, the programs using the most
  memory with **End** buttons (your own programs only), the disk type
  (HDD, SSD, NVMe) with advice, the start-up time and the slowest services.
- **Privacy & security**: a **firewall** (nftables, on by default: nothing
  from outside gets in except what printers and the hotspot need), **allow an
  app through the firewall** (shared folders, LocalSend, KDE Connect,
  Steam, remote desktop, SSH), **lock when
  the screen turns off** (on by default), disk encryption status, app
  permissions, and the **update history**.
- **Backup**: copy Desktop, Documents, Pictures, Videos (you choose) to a USB
  drive, by hand or **once a day by itself** while it is plugged in; **Restore
  everything** puts back missing or older files. Files deleted on the
  computer stay in the backup. **Reset desktop settings** (under Recovery)
  puts the look, taskbar, mouse, power and clock settings back as after
  installing, keeping your files, apps, Wi-Fi and keyboard languages.
- **Network troubleshooter**: checks the connection step by step (network,
  router, internet, web addresses) and says what to do. **Saved networks**
  can be forgotten.

**Apps and search**
- **System Information** (new app): the computer's model, processor,
  memory, firmware, **disk health** (SMART) and **battery wear**, plus a
  **Device Manager** listing every device and its driver, the ones without a
  driver first. **Copy all** gives a report to paste when asking for help.
- **Start search** now does sums (`12*(3+4)` → `= 84`, Enter copies it),
  finds files by name (recently opened ones first, then Desktop, Documents,
  Downloads, Pictures, Music), and ends with **Search the web**.
- **exFAT** USB drives and **Windows shared folders** (SMB) work in Files.
- More apps one click away in Software: Clocks, Calendar, Notes, Sound
  Recorder, Document Viewer, Xournal++ (PDF notes and signing), Fonts,
  Characters and a QR-code scanner.

**Windows programs and older Linux apps**
- The desktop now runs **X11 apps** too (through XWayland, started only
  when HorizonOS starts): Wine, Steam and older Linux programs open as
  normal windows, with taskbar buttons, Alt+Tab, snapping and Task View
  pictures. Before, they could not open on the desktop at all.
- **Windows programs** open with a double-click on the `.exe` or `.msi`
  file. The first time, HorizonOS prepares the Windows folder (about a
  minute) and gives Windows programs proper title bars you can drag.
- **Installed Windows programs appear in Start**, and Start search finds
  them.
- **Bottles** is one click away in Software: it runs each Windows program
  in its own space, with ready-made settings for games and common apps.
  **winetricks** is included, for the extra parts some programs ask for.

**Not in this version** (planned, or not possible yet, said plainly):
- No system snapshots: the disk is ext4, and a copy of the system would
  need several GB that small disks do not have. "Reset desktop settings"
  and the file backup cover the common cases; HorizonOS itself is put back
  by installing it again.
- The screen recorder records the picture only, not sound.
- Several monitors are supported by the compositor but not tested.
- Windows programs run through Wine, which is not Windows: many work, but
  not all. Programs with anti-cheat or copy protection that checks Windows,
  recent Adobe and Microsoft Office versions, and drivers for devices do
  not. Check a program at https://appdb.winehq.org first.

## New in 0.3.1

More of the Windows 11 tools people reach for every day:

- **Search settings from Start**: type "wifi", "printer", "storage" or
  "mouse" in the Start menu to open that setting.
- **Storage** (Settings): how full the disk is, and one-click cleanup of the
  Recycle Bin, temporary files and kept update files.
- **Startup apps** (Settings → Apps): choose which apps open by themselves
  when you sign in.
- **Airplane mode** and **Mobile hotspot** (Settings → Network & internet).
- **Microphone** level, mute and choice (Settings → System).
- **Rename this computer** (Settings → About).
- **Accessibility**: text size from 100% to 175%, transparency and dark mode.
- **Low battery warnings** at 10% and 5%, and a daily **update available**
  notice that opens HorizonOS Update when clicked.
- **Ctrl+Alt+Delete** opens the Task Manager, as on Windows.
- **Disk usage viewer** ("What uses space") shows which folders are big.

## New in 0.3.0

Made for people who have only used Windows:

- **Type in Arabic and other languages.** Settings → Time & language →
  Keyboard languages; the installer asks too. Switch with `Alt+Shift` or
  `Win+Space`, or click `ENG`/`ARA` on the taskbar.
- **Laptop keys work**: volume up/down, mute, microphone, screen brightness,
  play/pause and next track, each showing the new level for a moment.
- **Power & sleep** (Settings → System): the screen turns off after 10
  minutes without use, and a laptop on battery sleeps after 20 (both can be
  changed; a playing video keeps the screen on). Power modes: best battery
  life, balanced, best performance. A laptop opened from sleep shows its
  screen at once.
- **Mouse & touchpad** (Settings → Bluetooth & devices): pointer speed, tap
  to click, scroll direction, left-handed.
- **Printers**: network and USB printers work without drivers. Settings →
  Printers lists them, sets the default one and prints a test page.
- **Office documents look right**: fonts with the same sizes as Arial,
  Times New Roman, Courier, Calibri and Cambria, and English spelling in
  LibreOffice.
- **12-hour clock** if you like (Settings → Time & language).
- **More Windows shortcuts**: `Win+D` (show desktop), `Win+I` (Settings),
  `Win+A` (quick settings), `Win+S` (search in Start).
- **Installer**: asks for your time zone (type your city) and a second
  keyboard language. When Windows is on the computer, HorizonOS keeps the
  clock the way Windows does, so neither shows the wrong time after the
  other ran.
- More file types open in the right app (`.exe` and `.msi` with Wine, more
  video, music, picture and archive types).

## New in 0.2.3

- **New installer window, like Windows Setup.** It lists every disk with its
  partitions and unallocated space, and has **Delete**, **New** (size and
  file system), **Format** and **Delete all** buttons. Install HorizonOS in
  unallocated space or on a partition, and the other partitions, Windows
  too, are kept. Then make your account and watch a progress bar.
- **Start-up menu with Windows.** When HorizonOS is installed next to
  Windows, the computer now starts a menu (for 5 seconds) offering
  HorizonOS and Windows, instead of going straight to Windows: HorizonOS
  registers itself in the computer's firmware, puts itself first, and finds
  Windows on the disk.

## New in 0.2.2

- **Smoother and faster**: the desktop no longer redraws the whole screen
  every second or for every mouse move over the desktop. When the pointer
  moves, only the pointer is drawn again. On computers without a working
  graphics driver, frosted glass turns itself off, because blurring on the
  processor slowed everything down.

## New in 0.2.1

- **Desktop icons**: what is in your Desktop folder shows on the desktop.
  Click to select, double-click to open. Right-click the desktop for
  New folder, Open in Terminal, Change wallpaper and Settings.
- **Wallpaper**: Settings > Personalisation shows your pictures (put them in
  the Pictures folder); click one to make it the wallpaper.
- **Task View** (`Win+Tab`): every open window as a card; click to go to it,
  or the cross to close it. **Alt+Tab** shows the same while Alt is held;
  press Tab to move, let go of Alt to switch.
- **Clipboard history** (`Win+V`): what you copied lately; click one to copy
  it again, then `Ctrl+V`.
- **Emoji** (`Win+.`): every emoji, by group or by search; click one, then
  `Ctrl+V`.

## New in 0.2.0

- **HorizonOS Update window**: check, install and restart with clicks
  instead of the terminal.
- **Lock, Sleep, Sign out**: `Win+L` locks; the Start menu has Lock and a
  Power button with Sleep, Sign out, Restart and Shut down. The computer
  locks itself before it sleeps (closing the lid too).
- **Notifications**: pop-ups at the bottom right, a list with Clear all, and
  **Do not disturb** in quick settings (`Win+N`).
- **Settings app**: Wi-Fi, Bluetooth, sound, brightness, theme and glass,
  default apps, change password, time zone, updates, and About this computer.
  Quick settings has an *All settings* link.
- **Software (app store)**: popular apps, search Arch Linux and Flathub
  (Spotify, Zoom, VS Code, ...), install and remove with one click.
- **Disks**: GParted (create, delete, resize, move, format, label partitions)
  and GNOME Disks (disk health, speed test, disk images, write to USB).
- Apps that need your password (Disks, mounting drives in Files) now ask for
  it instead of failing.

## New in 0.1.1

- **Wi-Fi, Bluetooth and Sound pages** in quick settings, as on Windows:
  the arrow next to a tile opens the list of networks, Bluetooth devices
  (pair, connect, disconnect, forget) or sound outputs.
- **Wrong Wi-Fi password**: the password field stays open with the message
  right under it, so you can type it again.
- **Start menu**: type straight away to search, without clicking the box.
- **Touchpad**: tap to click, two-finger tap for right-click, natural
  scrolling, palm ignored while typing; three- or four-finger swipes: down
  shows the desktop, up brings the windows back, left and right switch
  windows; pinch to zoom in apps.
- **HorizonOS Update** in the Start menu.
- Minimised windows come back where they were.

## What is in this version

- Windows-style desktop: taskbar with open windows, Start menu with search,
  quick settings (Wi-Fi with network list, Bluetooth, volume, brightness,
  battery), Restart and Shut down.
- Frosted glass panels, drawn by HorizonOS's own compositor `horizon-comp`.
  If it cannot start on a computer, the desktop falls back to the labwc
  window manager automatically (with see-through glass, without blur).
- Familiar keys: `Win`, `Alt+Tab`, `Alt+F4`, `Win+Arrow` to snap and
  maximise, `Win+E`, `Print Screen`, `Ctrl+Shift+Esc`.
- Apps: Firefox, LibreOffice, VLC, file manager, text editor, calculator,
  photo viewer, archive tool, task manager, terminal.
- Windows programs through Wine (many work, not all).
- Optional gaming setup (Steam) from the Welcome window.
- Links to the WordCraft, GridCraft and DeckCraft office apps.

## Known limits

- Tested in virtual machines (BIOS and UEFI, 2 GB, emulated hard disk), not
  yet on a range of real PCs.
- With the HorizonOS compositor, apps that only support the older X11
  system (for example Steam) do not open yet. Choose the classic desktop for
  them: see "Classic desktop" in the install guide.
- The lock screen is a simple one (swaylock); our own with a clock and
  picture is planned. Screen resolution cannot be changed in Settings yet.
- No graphical login screen; English only; Secure Boot not supported.
