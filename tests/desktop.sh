#!/usr/bin/env bash
# Local-only regression tests, using a fresh DBus session and a synthetic X11 desktop.
set -euo pipefail
cd "$(dirname "$0")/.."
export TEST="$(mktemp -d)"
trap 'rm -rf "$TEST"' EXIT
export BIN="$PWD/src-tauri/target/release/quick-ask"
test -x "$BIN"
export GSETTINGS_BACKEND=memory GIO_USE_VFS=local GDK_BACKEND=x11 XDG_SESSION_TYPE=x11
export XDG_CONFIG_HOME="$TEST/config" XDG_CACHE_HOME="$TEST/cache" XDG_DATA_HOME="$TEST/data" XDG_RUNTIME_DIR="$TEST/run"
mkdir -p "$TEST/services" "$XDG_CONFIG_HOME/quick-ask-desktop" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
cp /usr/share/dbus-1/services/org.a11y.Bus.service "$TEST/services/"
cat > "$TEST/bus.conf" <<XML
<busconfig>
 <type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>
 <servicedir>$TEST/services</servicedir>
 <policy context="default">
  <allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/>
 </policy>
</busconfig>
XML
if [[ "${1:-}" == --gnome ]]; then
 # A private dconf service is needed so Shell, media keys and the app can
 # see the same settings without writing to the user's GNOME session.
 cp /usr/share/dbus-1/services/ca.desrt.dconf.service "$TEST/services/"
 mkdir -p "$TEST/home"
 env -i PATH="$PATH" TEST="$TEST" BIN="$BIN" HOME="$TEST/home" USER="$(id -un)" \
   XDG_CONFIG_HOME="$XDG_CONFIG_HOME" XDG_CACHE_HOME="$XDG_CACHE_HOME" \
   XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" XDG_DATA_HOME="$XDG_DATA_HOME" \
   XDG_SESSION_TYPE=x11 XDG_CURRENT_DESKTOP=GNOME GDK_BACKEND=x11 \
   LANG=C.UTF-8 LIBGL_ALWAYS_SOFTWARE=1 GIO_USE_VFS=local \
   xvfb-run -a -s '-screen 0 1240x860x24 +extension GLX' \
   dbus-run-session --config-file="$TEST/bus.conf" -- bash tests/gnome-session.sh
 exit
fi
for f in codex bridge api compatible setting auto picker screens; do
 xvfb-run -a -s '-screen 0 1240x860x24' dbus-run-session --config-file="$TEST/bus.conf" -- bash -eu -c '
    openbox --sm-disable >"$TEST/openbox.log" 2>&1 &
    sleep .5
    exec /usr/bin/python3 -B "tests/$1.py"
 ' test "$f"
done
