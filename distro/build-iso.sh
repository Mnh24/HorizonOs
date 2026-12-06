#!/usr/bin/env bash
# Builds the HorizonOS live and install image (an .iso file).
#
# Run as root on Arch Linux (or in an Arch container) with these packages:
#   archiso rust gcc pkgconf libxkbcommon libinput seatd mesa wayland
#
#   sudo distro/build-iso.sh [output directory]
#
# The image is based on Arch's own "releng" image profile, with the package
# list and the files under distro/iso/ replacing or adding to it.

set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$repo/out}
work=${HORIZON_ISO_WORK:-/var/tmp/horizon-iso}
releng=/usr/share/archiso/configs/releng

[ "$(id -u)" -eq 0 ] || { echo "Run this as root." >&2; exit 1; }
[ -d "$releng" ] || { echo "archiso is not installed." >&2; exit 1; }

echo "==> Building the HorizonOS programs"
(cd "$repo" && cargo build --release --locked -p horizon-shell -p horizon-session -p horizon-welcome -p horizon-comp -p horizon-updates -p horizon-settings -p horizon-store -p horizon-clipboard -p horizon-sysinfo -p horizon-installer)

case "${HORIZON_ISO_COMPRESSION:-zstd}" in
    xz) squashfs_options="'-comp' 'xz' '-Xbcj' 'x86' '-b' '1M' '-Xdict-size' '1M'" ;;
    zstd) squashfs_options="'-comp' 'zstd' '-Xcompression-level' '15' '-b' '1M'" ;;
    *) echo "HORIZON_ISO_COMPRESSION must be zstd or xz" >&2; exit 1 ;;
esac

echo "==> Preparing the image profile"
profile=$work/profile
rm -rf "$work"
mkdir -p "$work"
cp -r "$releng" "$profile"
root=$profile/airootfs

# Our package list replaces Arch's rescue-oriented one.
grep -Ev '^\s*(#|$)' "$repo/distro/iso/packages.x86_64" >"$profile/packages.x86_64"

# Start from no enabled services, then enable exactly the ones the desktop
# needs. (Arch's profile enables services for packages we do not ship.)
find "$root/etc/systemd/system" -type l -delete
find "$root/etc/systemd/system" -type d -empty -delete
rm -f "$root/etc/systemd/system/"{choose-mirror,livecd-alsa-unmuter,livecd-talk}.service
rm -f "$root/usr/local/bin/"{choose-mirror,Installation_guide,livecd-sound}
rm -rf "$root/etc/ssh" "$root/etc/motd" "$root/root/.zlogin" "$root/root/.automated_script.sh"
enable() { # enable <unit> <target>
    mkdir -p "$root/etc/systemd/system/$2.wants"
    ln -sf "/usr/lib/systemd/system/$1" "$root/etc/systemd/system/$2.wants/$1"
}
enable NetworkManager.service multi-user.target
enable systemd-resolved.service sysinit.target
enable systemd-timesyncd.service sysinit.target
enable bluetooth.service bluetooth.target
# Printing starts when something prints; Avahi finds network printers.
enable cups.socket sockets.target
enable cups.path multi-user.target
enable avahi-daemon.service multi-user.target
enable power-profiles-daemon.service graphical.target
enable horizon-firewall.service multi-user.target
# NetworkManager manages all connections; Arch's networkd files would fight it.
rm -rf "$root/etc/systemd/network" "$root/etc/systemd/networkd.conf.d" "$root/etc/systemd/system/systemd-networkd-wait-online.service.d"
mkdir -p "$root/etc/systemd/system/multi-user.target.wants"
ln -sf /etc/systemd/system/pacman-init.service "$root/etc/systemd/system/multi-user.target.wants/pacman-init.service"

# HorizonOS files.
cp -r "$repo/distro/iso/airootfs/." "$root/"
install -Dm755 "$repo/target/release/horizon-shell" "$root/usr/bin/horizon-shell"
install -Dm755 "$repo/target/release/horizon-session" "$root/usr/bin/horizon-session"
install -Dm755 "$repo/target/release/horizon-welcome" "$root/usr/bin/horizon-welcome"
install -Dm755 "$repo/target/release/horizon-comp" "$root/usr/bin/horizon-comp"
install -Dm755 "$repo/target/release/horizon-updates" "$root/usr/bin/horizon-updates"
install -Dm755 "$repo/target/release/horizon-settings" "$root/usr/bin/horizon-settings"
install -Dm644 "$repo/distro/apps/horizon-settings.desktop" "$root/usr/share/applications/horizon-settings.desktop"
install -Dm755 "$repo/target/release/horizon-store" "$root/usr/bin/horizon-store"
install -Dm644 "$repo/distro/apps/horizon-store.desktop" "$root/usr/share/applications/horizon-store.desktop"
install -Dm755 "$repo/target/release/horizon-clipboard" "$root/usr/bin/horizon-clipboard"
install -Dm644 "$repo/distro/apps/horizon-clipboard.desktop" "$root/usr/share/applications/horizon-clipboard.desktop"
install -Dm755 "$repo/target/release/horizon-sysinfo" "$root/usr/bin/horizon-sysinfo"
install -Dm644 "$repo/distro/apps/horizon-sysinfo.desktop" "$root/usr/share/applications/horizon-sysinfo.desktop"
install -Dm644 "$repo/distro/apps/horizon-recorder.desktop" "$root/usr/share/applications/horizon-recorder.desktop"
install -Dm644 "$repo/distro/apps/horizon-wine.desktop" "$root/usr/share/applications/horizon-wine.desktop"
install -Dm755 "$repo/target/release/horizon-installer" "$root/usr/bin/horizon-installer"
# The packages HorizonOS is made of, which Software will not remove.
grep -v '^#' "$repo/distro/iso/packages.x86_64" | sed '/^$/d' | install -Dm644 /dev/stdin "$root/usr/share/horizon/system-packages"
install -Dm644 "$repo/distro/labwc/rc.xml" "$root/usr/share/horizon/labwc/rc.xml"
install -Dm644 "$repo/distro/iso/horizon-session.desktop" "$root/usr/share/wayland-sessions/horizon.desktop"
install -Dm755 "$repo/distro/update/horizon-update" "$root/usr/local/bin/horizon-update"
install -Dm644 "$repo/distro/update/PACKAGES" "$root/usr/share/horizon/packages"
install -Dm644 "$repo/distro/update/horizon-update.desktop" "$root/usr/share/applications/horizon-update.desktop"
sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" >"$root/usr/share/horizon/version"
echo horizon-live >"$root/etc/hostname"

# Name, compression and file modes. zstd unpacks much faster than xz, which
# matters on slow processors, for a slightly larger image. Releases use xz
# (HORIZON_ISO_COMPRESSION=xz) to stay under GitHub's 2 GiB file limit.
sed -i \
    -e 's/^iso_name=.*/iso_name="horizonos"/' \
    -e 's/^iso_label=.*/iso_label="HORIZON_$(date --date="@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y%m)"/' \
    -e 's/^iso_publisher=.*/iso_publisher="HorizonOS"/' \
    -e 's/^iso_application=.*/iso_application="HorizonOS live and install image"/' \
    -e "s/^airootfs_image_tool_options=.*/airootfs_image_tool_options=($squashfs_options)/" \
    -e '/^file_permissions=(/,/^)/d' \
    "$profile/profiledef.sh"
cat >>"$profile/profiledef.sh" <<'PERMISSIONS'
file_permissions=(
  ["/etc/shadow"]="0:0:400"
  ["/root"]="0:0:750"
  ["/root/.gnupg"]="0:0:700"
  ["/etc/sudoers.d"]="0:0:750"
  ["/etc/sudoers.d/live"]="0:0:440"
  ["/usr/bin/horizon-shell"]="0:0:755"
  ["/usr/bin/horizon-session"]="0:0:755"
  ["/usr/bin/horizon-welcome"]="0:0:755"
  ["/usr/bin/horizon-comp"]="0:0:755"
  ["/usr/bin/horizon-updates"]="0:0:755"
  ["/usr/bin/horizon-settings"]="0:0:755"
  ["/usr/bin/horizon-store"]="0:0:755"
  ["/usr/bin/horizon-clipboard"]="0:0:755"
  ["/usr/bin/horizon-sysinfo"]="0:0:755"
  ["/usr/bin/horizon-installer"]="0:0:755"
  ["/usr/local/bin/horizon-install-gaming"]="0:0:755"
  ["/usr/local/bin/horizon-install"]="0:0:755"
  ["/usr/local/bin/horizon-install-window"]="0:0:755"
  ["/usr/local/bin/horizon-update"]="0:0:755"
  ["/usr/local/bin/horizon-lock"]="0:0:755"
  ["/usr/local/bin/horizon-notifications"]="0:0:755"
  ["/usr/local/bin/horizon-keys"]="0:0:755"
  ["/usr/local/bin/horizon-wine"]="0:0:755"
)
PERMISSIONS

# Boot menu texts.
grep -rl 'Arch Linux' "$profile/syslinux" "$profile/grub" "$profile/efiboot" |
    xargs sed -i -e 's/Arch Linux install medium/HorizonOS/g' -e 's/Arch Linux/HorizonOS/g'

if [ -n "${HORIZON_ISO_FREE_SPACE:-}" ]; then
    echo "==> Removing build files to make room for the image"
    rm -rf "$repo/target" "${CARGO_HOME:-$HOME/.cargo}/registry" "${CARGO_HOME:-$HOME/.cargo}/git"
    pacman -Scc --noconfirm >/dev/null || true
    df -h "$out" "$work" || true
fi

echo "==> Building the image"
mkdir -p "$out"
mkarchiso -v -w "$work/work" -o "$out" "$profile"
ls -lh "$out"/*.iso
