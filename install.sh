#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
app="$HOME/.local/bin/quick-ask-desktop"
share="${XDG_DATA_HOME:-$HOME/.local/share}"
launcher="$share/applications/quick-ask-desktop.desktop"
icon="$share/icons/hicolor/128x128/apps/quick-ask-desktop.png"
binary=src-tauri/target/release/quick-ask
png=src-tauri/icons/icon.png
if [ -f quick-ask ]; then binary=quick-ask; png=icon.png; fi
test -x "$binary" || { echo "先构建应用或使用预编译安装包。"; exit 1; }
if [ "$binary" = "src-tauri/target/release/quick-ask" ] \
  && [ -f dist/index.html ] \
  && [ "$binary" -ot dist/index.html ]; then
  echo "应用二进制早于前端资源，请先成功运行 scripts/build.sh。"
  exit 1
fi
install -d "$(dirname "$app")" "$(dirname "$launcher")" "$(dirname "$icon")"
install -m 755 "$binary" "$app.new"
mv -f "$app.new" "$app"
install -m 644 "$png" "$icon"
cat > "$launcher" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Quick Ask
GenericName=快速提问
Comment=对选中文字、界面控件或截图提问
Exec="$app" --settings
Icon=quick-ask-desktop
Terminal=false
Categories=Utility;
StartupNotify=false
StartupWMClass=Quick-ask
DESKTOP
if command -v update-desktop-database >/dev/null; then update-desktop-database "$share/applications" || true; fi
echo "已安装 $app"
