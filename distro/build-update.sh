#!/usr/bin/env bash
# Builds the HorizonOS update file, horizonos-update-x86_64.tar.gz, which
# installed computers download (see update/horizon-update).
#
#   distro/build-update.sh OUTPUT_FOLDER
#
# It holds HorizonOS's own programs and settings files, never the live-image
# or installer files, and never user settings.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
out=${1:?usage: build-update.sh OUTPUT_FOLDER}
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml")
[ -n "$version" ] || { echo "No version in Cargo.toml" >&2; exit 1; }

(cd "$repo" && cargo build --release --locked -p horizon-shell -p horizon-session -p horizon-welcome -p horizon-comp -p horizon-updates -p horizon-settings -p horizon-store -p horizon-clipboard -p horizon-sysinfo)

stage=$(mktemp -d)
bundle=$stage/horizonos-update
files=$bundle/files
mkdir -p "$files"
for program in horizon-shell horizon-session horizon-welcome horizon-comp horizon-updates horizon-settings horizon-store horizon-clipboard horizon-sysinfo; do
    install -Dm755 "$repo/target/release/$program" "$files/usr/bin/$program"
done
install -Dm644 "$repo/distro/labwc/rc.xml" "$files/usr/share/horizon/labwc/rc.xml"
install -Dm644 "$repo/distro/iso/horizon-session.desktop" "$files/usr/share/wayland-sessions/horizon.desktop"
install -Dm755 "$repo/distro/update/horizon-update" "$files/usr/local/bin/horizon-update"
install -Dm644 "$repo/distro/apps/horizon-settings.desktop" "$files/usr/share/applications/horizon-settings.desktop"
install -Dm644 "$repo/distro/apps/horizon-store.desktop" "$files/usr/share/applications/horizon-store.desktop"
install -Dm644 "$repo/distro/apps/horizon-clipboard.desktop" "$files/usr/share/applications/horizon-clipboard.desktop"
install -Dm644 "$repo/distro/apps/horizon-sysinfo.desktop" "$files/usr/share/applications/horizon-sysinfo.desktop"
install -Dm644 "$repo/distro/apps/horizon-recorder.desktop" "$files/usr/share/applications/horizon-recorder.desktop"
install -Dm644 "$repo/distro/apps/horizon-wine.desktop" "$files/usr/share/applications/horizon-wine.desktop"
grep -v '^#' "$repo/distro/iso/packages.x86_64" | sed '/^$/d' | install -Dm644 /dev/stdin "$files/usr/share/horizon/system-packages"
install -Dm644 "$repo/distro/update/horizon-update.desktop" "$files/usr/share/applications/horizon-update.desktop"

# System files shared with the install image; live-only ones stay out.
airootfs=$repo/distro/iso/airootfs
for path in \
    etc/profile.d/zz-horizon-session.sh \
    etc/sysctl.d/99-horizon-memory.conf \
    etc/systemd/zram-generator.conf \
    etc/horizon/firewall.nft \
    usr/lib/systemd/system/horizon-firewall.service \
    etc/udev/rules.d/60-horizon-io-scheduler.rules \
    etc/xdg/mimeapps.list \
    usr/local/bin/horizon-install-gaming \
    usr/local/bin/horizon-lock \
    etc/xdg/mako/config \
    etc/systemd/user/mako.service.d/horizon.conf \
    usr/local/bin/horizon-notifications \
    usr/local/bin/horizon-keys \
    usr/local/bin/horizon-wine \
    usr/local/share/dbus-1/services/fr.emersion.mako.service \
    usr/share/applications/horizon-welcome.desktop; do
    mode=644
    [ -x "$airootfs/$path" ] && mode=755
    install -Dm"$mode" "$airootfs/$path" "$files/$path"
done

# Updates must never touch personal files: only usr/ and etc/ may be inside.
if [ -n "$(find "$files" -mindepth 1 -maxdepth 1 ! -name usr ! -name etc)" ]; then
    echo "The update file may only contain usr/ and etc/." >&2
    exit 1
fi

echo "$version" >"$bundle/VERSION"
install -m755 "$repo/distro/update/install.sh" "$bundle/install.sh"
install -Dm644 "$repo/distro/update/PACKAGES" "$files/usr/share/horizon/packages"
: >"$bundle/REMOVED"

mkdir -p "$out"
tar -czf "$out/horizonos-update-x86_64.tar.gz" -C "$stage" horizonos-update
rm -rf "$stage"
ls -lh "$out/horizonos-update-x86_64.tar.gz"
