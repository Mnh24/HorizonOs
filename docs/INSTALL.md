# Installing HorizonOS

HorizonOS comes as one file, `horizonos-<date>-x86_64.iso`. Starting a
computer from it gives you the HorizonOS desktop without changing anything on
the computer ("live" mode). From there you can install it to the disk.

> **Early version.** It has been tested in emulated PCs with 2 GB of memory
> and a hard disk, with both kinds of start-up (BIOS and UEFI): live desktop,
> install, and start from the installed disk. It has **not** been tested on
> real hardware yet. Try it in a virtual machine first. On a
> real PC, the installer erases the whole disk you choose: back up anything
> you need.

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

1. **Back up your files.** Installing erases the disk you install on,
   including Windows and everything else on it.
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

1. Open the Start menu and choose **Install HorizonOS**.
2. Answer the questions:

   | Question | What to enter |
   | --- | --- |
   | Disk to install on | One of the disks listed, for example `/dev/sda` |
   | Your user name | Lower-case letters and digits, for example `ahmed` |
   | Password | Typed twice. Nothing is shown while you type. |
   | Name for this computer | Any name, or press Enter for `horizon` |
   | Sign in automatically | Enter for yes; `n` to be asked for the password at start |
   | Type ERASE | `ERASE` in capitals. This is the last chance to cancel. |

3. Wait for "HorizonOS is installed". No internet connection is needed.
   Copying takes roughly 5 to 15 minutes, longer on a slow hard drive.
4. Open the Start menu and press **Shut down**, remove the USB stick (in VirtualBox: **Devices → Optical
   Drives → Remove disk**), and start the computer again.

![The installer asking its questions](images/installer.png)

## After installing

![HorizonOS started from the installed disk](images/installed-system.png)

- If you chose not to sign in automatically, the computer starts at a text
  prompt: type your user name and password, and the desktop starts.
- **Internet by cable** works by itself. For **Wi-Fi**, click the network and
  sound icons at the bottom right, open **Wi-Fi networks**, pick your network
  and type its password.
- **Updates**: see [Updating](#updating) below.
- **Windows programs**: Wine is included. In *Thunar* (the file manager),
  right-click a `.exe` file and open it with *Wine Windows Program Loader*,
  or run `wine program.exe` in *Foot*. The first start takes a minute while
  Wine sets itself up. Many Windows programs work; not all do.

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
| `Win+Left`, `Win+Right` | Snap the window to half the screen |
| `Win+Up` | Maximise the window |
| `Win+E` | File manager |
| `Win+T` | Terminal |
| `Win+L` | Lock the computer (type your password to come back) |
| `Win+N` | Notifications, and Do not disturb |
| `Win+V` | Clipboard history: what you copied lately |
| `Win+.` | Emoji |
| `Print Screen` | Screenshot of the whole screen, saved in Pictures/Screenshots |
| `Win+Shift+S` | Screenshot of an area you pick |
| `Ctrl+Shift+Esc` | Task manager |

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

The touchpad ignores your palm while you type. On the classic desktop,
tapping, scrolling and pinch-to-zoom work, but the three- and four-finger
swipes do not.

## Known limits of this version

- No graphical login screen yet.
- Bluetooth devices are paired in a separate window (*Bluetooth devices* in
  quick settings), not in the panel itself.
- Sleep, lock and sign-out are not in the Start menu yet (Shut down and
  Restart are).
- The installer uses the whole disk; it cannot install next to Windows.
- Secure Boot is not supported.
- English only.
