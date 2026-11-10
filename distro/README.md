# Distribution

Everything needed to turn the Rust programs into an installable system.

| Path | Purpose |
| --- | --- |
| `build-iso.sh` | Builds the install image. Run as root on Arch Linux; see the top of the file. |
| `iso/packages.x86_64` | The packages in the image. |
| `iso/airootfs/` | Files copied into the image: live user, desktop auto-start, memory and hard-drive settings, and the installer (`usr/local/bin/horizon-install`). |
| `iso/horizon-session.desktop` | Session entry for login managers. |
| `labwc/rc.xml` | Window-manager settings: Windows key, snapping, title bars. |

The image is Arch Linux's standard image profile ("releng") with our package
list and files replacing or added to it; `build-iso.sh` shows each change.
`.github/workflows/iso.yml` runs the same script on GitHub and attaches the
image to the run.

How to install the result is in [docs/INSTALL.md](../docs/INSTALL.md).

## How the installer works

`horizon-install` copies the running live system to the disk, so it needs no
internet connection. It then removes the live-only pieces, creates the user,
builds the kernel start-up files for that computer and installs the GRUB
bootloader (BIOS or UEFI). It erases the whole disk it is given.

Tested in an emulated BIOS PC with 2 GB of memory. The UEFI path is written
but has not been run yet.
