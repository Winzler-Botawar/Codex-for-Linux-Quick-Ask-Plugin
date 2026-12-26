#!/usr/bin/env bash
# Run only inside the temporary desktop created by desktop.sh --gnome.
set -euo pipefail
[[ -n "$TEST" && "$HOME" == "$TEST/home" && "$XDG_CONFIG_HOME" == "$TEST/config" ]]
[[ "$DISPLAY" != :0 && "$DISPLAY" != :1 && "$XDG_RUNTIME_DIR" == "$TEST/run" ]]
cleanup_desktop() {
  kill $(jobs -pr) 2>/dev/null || true
  wait || true
}
trap cleanup_desktop EXIT
gsettings set org.gnome.desktop.interface enable-animations false
gsettings set org.gnome.shell disable-user-extensions true
gnome-shell --x11 --sm-disable > "$TEST/shell.log" 2>&1 &
sleep 2
/usr/libexec/gsd-media-keys > "$TEST/gsd.log" 2>&1 &
sleep 1.5
for name in org.gnome.Shell org.gnome.SettingsDaemon.MediaKeys; do
  gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.NameHasOwner "$name" | grep true
done
mkdir -p "$XDG_CONFIG_HOME/fcitx5"
printf '[Hotkey/AltTriggerKeys]\n0=Shift_L\n' > "$XDG_CONFIG_HOME/fcitx5/config"
cat > "$XDG_CONFIG_HOME/fcitx5/profile" <<'CONF'
[Groups/0]
Name=Test
Default Layout=cn
DefaultIM=pinyin

[Groups/0/Items/0]
Name=keyboard-cn

[Groups/0/Items/1]
Name=pinyin

[GroupOrder]
0=Test
CONF
export GTK_IM_MODULE=fcitx XMODIFIERS="@im=fcitx" QT_IM_MODULE=fcitx
fcitx5 -D --disable=cloudpinyin > "$TEST/fcitx.log" 2>&1 &
sleep .8
/usr/bin/python3 -B tests/gnome.py
