#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
server_dir="$root/server"
binary="$server_dir/target/release/quick-ask-server"
env_file="$server_dir/.env"
service_dir="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
service_file="$service_dir/quick-ask-server.service"

test -x "$binary" || {
  echo "先运行 scripts/build.sh 构建本地 Relay。" >&2
  exit 1
}
test -f "$env_file" || {
  echo "缺少 $env_file，请先从 .env.example 创建配置。" >&2
  exit 1
}

mkdir -p "$service_dir"
cat >"$service_file" <<SERVICE
[Unit]
Description=Quick Ask local Relay server
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
WorkingDirectory=$server_dir
EnvironmentFile=$env_file
ExecStart=$binary
Restart=on-failure
RestartSec=3
NoNewPrivileges=true
PrivateTmp=true

[Install]
WantedBy=default.target
SERVICE

systemctl --user daemon-reload
systemctl --user enable --now quick-ask-server.service
echo "已启用 quick-ask-server.service"
echo "查看状态：systemctl --user status quick-ask-server.service"
