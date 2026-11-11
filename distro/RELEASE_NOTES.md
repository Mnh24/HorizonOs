HorizonOS is a simple, Windows-style desktop for PCs and laptops, built on
Linux, with the desktop written in Rust. It is tuned to stay quick on PCs with
2 GB of memory and a hard drive.

**This is an early version.** Try it in a virtual machine first. Installing it
on a PC erases the whole disk you choose.

## Download

- `horizonos-<date>-x86_64.iso` (about 1.8 GB): the live and install image. Start a PC or
  virtual machine from it to try HorizonOS without changing anything, then
  choose **Install HorizonOS** to put it on the disk.
- `SHA256SUMS`: to check the download. On Linux or macOS run
  `sha256sum -c SHA256SUMS` in the download folder; on Windows,
  `certutil -hashfile horizonos-<date>-x86_64.iso SHA256` and compare.

## How to install

The full guide, with pictures, is
[docs/INSTALL.md](https://github.com/mnh24/horizonos/blob/v0.1.0/docs/INSTALL.md).

**Virtual machine (VirtualBox)**

1. New machine: type *Linux*, version *Arch Linux (64-bit)*, ISO image: the
   downloaded file; 2048 MB memory or more, 2 processors, a new 20 GB disk.
   In *Settings > System*, tick **Enable EFI**.
2. Start it. The desktop appears with the Welcome window.
3. In Welcome (or the Start menu), choose **Install HorizonOS** and answer
   the questions. Type `ERASE` to confirm.
4. When it says "HorizonOS is installed", open the Start menu, press
   **Shut down**, remove the ISO (*Devices > Optical drives*), and start
   the machine again.

**Real PC**

1. Back up your files. Installing erases the disk you choose, including
   Windows.
2. Write the ISO to a USB stick of 4 GB or more with
   [Rufus](https://rufus.ie) (choose *DD image* mode if asked) or
   [balenaEtcher](https://etcher.balena.io).
3. Plug it in, switch the PC on and press the boot-menu key (often `F12`,
   `F9`, `F11` or `Esc`), and choose the USB stick. Turn **Secure Boot** off
   in the firmware settings if the stick does not appear.
4. Continue from step 2 of the virtual machine steps.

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
- No graphical login screen; English only; Secure Boot not supported; the
  installer uses the whole disk.
