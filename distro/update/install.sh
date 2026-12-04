#!/bin/sh
# Installs this HorizonOS update on a computer that already runs HorizonOS.
#
#   tar -xzf horizonos-update-x86_64.tar.gz
#   sudo horizonos-update/install.sh
#
# Computers with HorizonOS 0.1.1 or newer can instead open
# "HorizonOS Update" in the Start menu, or run: horizon-update FILE
set -e
[ "$(id -u)" -eq 0 ] || exec sudo "$0" "$@"
dir=$(cd "$(dirname "$0")" && pwd)
"$dir/files/usr/local/bin/horizon-update" --apply-dir "$dir"
echo
echo "Restart the computer to start using the update."
echo "From now on, updates are in the Start menu: HorizonOS Update."
