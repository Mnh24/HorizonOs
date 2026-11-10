# shellcheck shell=sh
# Start the HorizonOS desktop after signing in on the first console.
# The "zz-" prefix makes this run after the other files here, such as the one
# that sets the language, so the desktop inherits their settings.
if [ -z "${WAYLAND_DISPLAY:-}" ] && [ "$(id -u)" -ge 1000 ] && [ "$(tty)" = /dev/tty1 ]; then
    horizon-session >"${XDG_RUNTIME_DIR:-/tmp}/horizon-session.log" 2>&1
    echo "The HorizonOS desktop has ended. Type 'horizon-session' to start it again,"
    echo "or 'less \$XDG_RUNTIME_DIR/horizon-session.log' to see why it stopped."
fi
