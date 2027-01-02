// Keep the Windows context generator on the same version as tauri-macros.
use tauri_codegen as _;

fn main() {
    // Tauri embeds the frontend assets during the build. Cargo otherwise may
    // reuse the old binary after only dist/ changed.
    println!("cargo:rerun-if-changed=../dist");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    tauri_build::build()
}
