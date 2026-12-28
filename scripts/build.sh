#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Optional local staging directory for development packages extracted under usr/.
if [[ -n "${QUICK_ASK_SDK:-}" ]]; then
  lib="$QUICK_ASK_SDK/usr/lib/x86_64-linux-gnu"
  export PKG_CONFIG_PATH="$lib/pkgconfig:$QUICK_ASK_SDK/usr/share/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
  export LIBRARY_PATH="$lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
  export LD_LIBRARY_PATH="$lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  export CPATH="$QUICK_ASK_SDK/usr/include:$lib/glib-2.0/include${CPATH:+:$CPATH}"
fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
if [[ ! -x node_modules/.bin/vite ]]; then npm ci; fi
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo build --locked --release --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path server/Cargo.toml
cargo build --locked --release --manifest-path server/Cargo.toml
