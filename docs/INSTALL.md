# Installing HorizonOS

HorizonOS comes as one file, `horizonos-<date>-x86_64.iso`. Starting a
computer from it gives you the HorizonOS desktop without changing anything on
the computer ("live" mode). From there you can install it to the disk.

> **Early version.** It has been tested in emulated PCs with 2 GB of memory
> and a hard disk, with both kinds of start-up (BIOS and UEFI): live desktop,
> install, and start from the installed disk. It has **not** been tested on
> real hardware yet. Try it in a virtual machine first. On a
> real PC, back up anything you need: the installer can keep Windows, but a
> partition you delete or install on is erased.

## What you need

| | Minimum |
| --- | --- |
| Processor | 64-bit Intel or AMD (any PC from about 2008 on) |
| Memory | 2 GB |
| Disk | 12 GB, hard drive or SSD |
| Install media | A USB stick of 4 GB or more (real PC only) |

## 1. Get the image

**Download it** from the download page,
<https://github.com/Mnh24/horizonos-releases/releases>: open the newest
version, and download `horizonos-<date>-x86_64.iso` (about 1.8 GB)
and `SHA256SUMS` under *Assets*. Test builds of every change are under
**Actions → Install image** (newest green run → *Artifacts*).

**Or build it yourself** on Arch Linux:

```sh
sudo pacman -S archiso rust gcc pkgconf libxkbcommon libinput seatd mesa wayland git
git clone https://github.com/mnh24/horizonos
cd horizonos
sudo distro/build-iso.sh        # the image is written to out/
```

## 2a. Install in a virtual machine

These steps use [VirtualBox](https://www.virtualbox.org), which is free for
Windows, macOS and Linux. Other virtual machine programs work the same way.

1. **New** → Name: `HorizonOS`, ISO image: the `.iso` file, Type: **Linux**,
   Version: **Arch Linux (64-bit)**. Tick **Skip unattended installation** if
   it is offered.
2. Memory: **2048 MB** or more. Processors: **2** or more.
3. Hard disk: create a new one of **20 GB**.
4. **Start** the machine. Press Enter at the boot menu, or wait.
5. The HorizonOS desktop appears. Continue with step 3 below.

![The live desktop with the Welcome window, in a virtual machine](images/live-desktop.png)

## 2b. Install on a real PC

1. **Back up your files.**
   - **To keep Windows** (choose at start-up between Windows and HorizonOS),
     make room first: in Windows, open *Disk Management* (right-click the
     Start button), right-click the **C:** partition, choose **Shrink
     Volume** and shrink it by 30 000 MB or more (12 000 MB at least). This
     leaves *Unallocated* space for HorizonOS.
   - To use the whole disk, nothing to prepare: the installer can delete
     the old partitions.
2. **Write the image to a USB stick** (this erases the stick):
   - Windows: [Rufus](https://rufus.ie). Select the stick and the `.iso`,
     press **Start**, and choose **DD image mode** if asked.
   - Windows, macOS, Linux: [balenaEtcher](https://etcher.balena.io). Choose
     the `.iso`, choose the stick, press **Flash**.
   - Linux terminal: `sudo dd if=horizonos-*.iso of=/dev/sdX bs=4M status=progress oflag=sync`
     (replace `sdX` with the stick; check with `lsblk`).
3. **Start the PC from the stick.** Plug it in, switch the PC on and
   immediately press the boot-menu key. It is usually `F12` (Dell, Lenovo),
   `F9` or `Esc` (HP), `F8` or `Esc` (Asus), `F12` (Acer), `F11` (MSI). Choose
   the USB stick.
   - If the stick is not offered, open the firmware setup (`F2` or `Del`) and
     turn **Secure Boot** off. HorizonOS does not support Secure Boot yet.
4. Press Enter at the boot menu, or wait. The HorizonOS desktop appears.

## 3. Run the installer

You can use the live desktop first to check that your screen, keyboard and
network work.

1. In the Welcome window or the Start menu, choose **Install HorizonOS**,
   then **Next**.
2. **Where do you want to install HorizonOS?** The window lists each disk
   with its partitions and *Unallocated space*, like Windows Setup:
   - **Next to Windows:** click the **Unallocated space** (made by *Shrink
     Volume*, see above) and press **Next**. Windows' partitions are kept.
   - **On a partition you do not need:** click it and press **Next**; it is
     erased. Or click it, press **Delete**, then choose the unallocated
     space.
   - **Whole disk:** click the disk, press **Delete all**, then choose the
     unallocated space.
   - **New** makes a partition in unallocated space (size in GB; ext4, NTFS
     or FAT32) and **Format** erases one, for example for a data partition.
     You do not need them to install.
   - Every Delete, New and Format asks first. Do not delete the partitions
     called *System (EFI)* or *Windows* if you want to keep Windows.
   ![Choosing where to install, next to Windows](images/installer.png)

3. **Your account:** user name (small letters, for example `ahmed`),
   password twice, computer name, and whether to sign in automatically.
4. **Ready to install** shows what will happen. Press **Install** and wait;
   no internet connection is needed. Copying takes roughly 5 to 15 minutes,
   longer on a slow hard drive.
5. When it says **HorizonOS is installed**, remove the USB stick (in
   VirtualBox: **Devices → Optical Drives → Remove disk**) and press
   **Restart now**.

### The start-up menu (HorizonOS and Windows)

On a computer with Windows, a menu now appears for 5 seconds at every start:
**HorizonOS** (the first, started when you wait) and **Windows Boot
Manager**. Use the arrow keys and Enter to choose.

If the computer still goes straight to Windows (some laptops only start
Windows' own entry), switch it on and press the boot-menu key (`F12`, `F9`,
`F8` or `Esc`, see above), and choose **HorizonOS**. To make it permanent,
open the firmware setup (`F2` or `Del`), and under *Boot* put **HorizonOS**
first in the boot order. After a big Windows update, Windows sometimes puts
itself first again; fix it the same way.

The installer is also a command, for automated installs:
`sudo horizon-install` (see the comments at the top of
`/usr/local/bin/horizon-install`).

## After installing

![HorizonOS started from the installed disk](images/installed-system.png)

- If you chose not to sign in automatically, the computer starts at a text
  prompt: type your user name and password, and the desktop starts.
- **Internet by cable** works by itself. For **Wi-Fi**, click the network and
  sound icons at the bottom right, open **Wi-Fi networks**, pick your network
  and type its password.
- **Updates**: see [Updating](#updating) below.
- **Windows programs**: Wine is included. Double-click a `.exe` or `.msi`
  file in *Files* to open or install it. The first time takes about a
  minute while HorizonOS prepares the Windows folder (`~/.wine`). Installed
  programs appear in Start like any app. For programs that need special
  settings, install **Bottles** from *Software*: it keeps each program in
  its own space and has ready-made settings for games and common apps.
  `winetricks` (in *Foot*) adds parts some programs ask for, such as
  `winetricks corefonts vcrun2019`. Many Windows programs work; not all do:
  check one at [appdb.winehq.org](https://appdb.winehq.org).

![Windows Notepad running through Wine](images/wine-notepad.png)

## Updating

No USB stick is needed: the computer downloads the update itself. Your
files, settings and apps are kept.

**HorizonOS 0.1.1 and newer:** open the Start menu and choose **HorizonOS
Update**. The window shows your version and the newest one. Press
**Install**, type your password, and wait while it shows the progress
(tick *Also update apps* to update Firefox, LibreOffice and the Linux system
too). Press **Restart now** when it is done.

An update file you downloaded yourself (in *Downloads*) is listed in the same
window under *From a downloaded file*; press **Install** next to it.

**Without internet on the computer:** on any computer, download
`horizonos-update-x86_64.tar.gz` from the newest release on the download
page (<https://github.com/Mnh24/horizonos-releases/releases>), copy it into
*Downloads* on the HorizonOS computer (for example with a USB stick), and
install it from **HorizonOS Update** as above. Some new features need
extra Arch packages; those are installed the next time the computer is
online and you run HorizonOS Update.

**From HorizonOS 0.1.0** (it has no HorizonOS Update yet): download
`horizonos-update-x86_64.tar.gz` as above, then in *Foot* run:

```sh
cd ~/Downloads
tar -xzf horizonos-update-x86_64.tar.gz
sudo horizonos-update/install.sh
```

Type your password when asked and restart. After that, updates are in the
Start menu.

## The Welcome window

The Welcome window opens when the desktop starts. It has shortcuts to the
installer, files, browser and terminal, a **Set up gaming** button (installs
Steam; needs internet), and links to the **WordCraft**, **GridCraft** and
**DeckCraft** office apps. Those are not built in because they are still in
early development: open a website, go to *Releases*, and download the Linux
`.AppImage` file. LibreOffice is already installed for Word, Excel and
PowerPoint files.

Untick *Show this window when the desktop starts* to stop it opening. It
stays in the Start menu as **Welcome**.

![The Welcome window](images/welcome.png)

## Classic desktop

HorizonOS normally runs on its own compositor, which draws the frosted
glass. Apps that only support the older X11 system, such as Steam, do not
open there yet. For them, open **Welcome**, tick **Use the classic desktop
from the next start**, and restart. The classic desktop looks the same,
with see-through glass instead of frosted. Untick it to go back.

If the HorizonOS compositor cannot start on a computer, the classic desktop
starts by itself.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Win` | Open or close the Start menu |
| `Alt+Tab` | Switch windows: keep Alt held and press Tab to choose, let go to switch |
| `Win+Tab` | Task View: every open window; click one, or its cross to close it |
| `Alt+F4` | Close the window |
| `Win+Left`, `Win+Right` | Snap the window to half the screen (or drag it to an edge or corner) |
| `Win+Up`, `Win+Down` | Maximise; on a snapped half, make it a quarter |
| `Win+Ctrl+D` | New virtual desktop |
| `Win+Ctrl+Left`, `Win+Ctrl+Right` | Switch virtual desktop |
| `Win+Ctrl+F4` | Close this virtual desktop (its windows move to the next) |
| `Win+Ctrl+Shift+Left/Right` | Move the window to the next virtual desktop |
| `Win+E` | File manager |
| `Win+T` | Terminal |
| `Win+L` | Lock the computer (type your password to come back) |
| `Win+N` | Notifications, and Do not disturb |
| `Win+V` | Clipboard history: what you copied lately |
| `Win+.` | Emoji |
| `Print Screen` | Screenshot of the whole screen, saved in Pictures/Screenshots |
| `Win+Shift+S` | Screenshot of an area you pick |
| `Win+Alt+R` | Start or stop recording the screen (saved in Videos/Screen recordings) |
| `Ctrl+Shift+Esc` or `Ctrl+Alt+Delete` | Task manager |
| `Win+D` | Show the desktop; press again to bring the windows back |
| `Win+I` | Settings |
| `Win+A` | Quick settings (Wi-Fi, sound, brightness) |
| `Win+S` | Search apps, settings and files, do sums, or search the web (or just start typing in the Start menu) |
| `Alt+Shift` or `Win+Space` | Switch keyboard language (for example English and Arabic) |
| Volume, mute, brightness and play keys | Work as on Windows, and show the new level |

## Settings you may look for

| On Windows | In HorizonOS |
| --- | --- |
| Storage, Disk Cleanup | **Settings → Storage**: empty the Recycle Bin, delete temporary and update files |
| Startup apps | **Settings → Apps → Startup apps**: add an app, or turn one off |
| Airplane mode | **Settings → Network & internet** |
| Mobile hotspot | **Settings → Network & internet → Mobile hotspot** (shares a cable connection over Wi-Fi) |
| Microphone | **Settings → System → Microphone**: level, mute, which microphone |
| Rename this PC | **Settings → About → Rename this computer** |
| Text size | **Settings → Accessibility → Text size** (100% to 175%) |
| Searching for a setting | Type it in the Start menu, for example "wifi", "printer" or "storage" |
| Task Manager, performance | **Settings → Performance**: desktop look, memory, programs using the most memory |
| Windows Security, firewall | **Settings → Privacy & security** (also "Allow apps through the firewall") |
| Reset settings | **Settings → Backup → Recovery → Reset desktop settings** (files kept) |
| Xbox Game Bar screen recording | `Win+Alt+R`, or *Record screen* in Start |
| File History, Backup | **Settings → Backup** (to a USB drive) |
| Network troubleshooter | **Settings → Network & internet → Network troubleshooter** |
| Accent colour | **Settings → Personalisation → Accent colour** |
| System Information, Device Manager | The **System Information** app (also in **Settings → About**) |

HorizonOS also warns when the battery is low (10%, and again at 5%), and
says once a day when a new version is ready to install.

## Typing in Arabic and other languages

The installer asks for a second keyboard language ("Also type in"). To add
or remove one later: **Settings → Time & language → Keyboard languages**.
With two or more, the taskbar shows the one in use (`ENG`, `ARA`); click it,
or press `Alt+Shift` or `Win+Space`, to switch.

## Printing

Printers made in the last ten years usually need no setup: turn the printer
on and connect it to the same Wi-Fi as the computer, or with a USB cable,
then print from any app with `Ctrl+P`. **Settings → Printers** lists them,
chooses the default one and prints a test page. Older printers that need a
driver: **Advanced printer settings** there.

## Power and sleep

**Settings → System → Power & sleep**: the power mode (best battery life,
balanced, best performance), when the screen turns off (10 minutes at
first), and when the computer sleeps (after 20 minutes on battery; never
when plugged in, at first). A playing video keeps the screen on. Closing a
laptop's lid also puts it to sleep.

## Laptop touchpad

| Gesture | Action |
| --- | --- |
| Tap with one finger | Click |
| Tap with two fingers | Right-click |
| Tap, then tap and slide | Drag |
| Slide two fingers | Scroll (the page follows your fingers, as on Windows) |
| Pinch two fingers | Zoom, in apps that support it (Firefox, photo viewer) |
| Three or four fingers down | Show the desktop (minimise all windows) |
| Three or four fingers up | Bring those windows back, or open the Start menu |
| Three or four fingers left or right | Switch to the previous or next window |

The touchpad ignores your palm while you type. Pointer speed, tap to click,
scroll direction and left-handed buttons are in **Settings → Bluetooth &
devices → Mouse & touchpad**. On the classic desktop,
tapping, scrolling and pinch-to-zoom work, but the three- and four-finger
swipes do not.

## Known limits of this version

- No graphical login screen yet.
- Bluetooth devices are paired in a separate window (*Bluetooth devices* in
  quick settings), not in the panel itself.
- No system snapshots or "Reset this PC": **Settings → Backup** copies your
  files to a USB drive; HorizonOS itself is put back by installing it again.
- The screen recorder does not record sound; several monitors are not tested.
- Windows programs (`.exe`) open with Wine, but many do not work.
- Secure Boot is not supported.
- English only.
