//! WebView2 is the only prerequisite the installer can provision.
//! This module does not depend on an account, a CLI or a working webview.
use std::{fs, os::windows::process::CommandExt, process::Command, thread, time::Duration};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

// build-windows-setup.ps1 verifies the Microsoft Authenticode signature
// before building. Never execute a bootstrapper found by searching PATH.
const BOOTSTRAPPER: &[u8] = include_bytes!(env!("QUICK_ASK_WEBVIEW2_BOOTSTRAPPER"));

fn available() -> bool {
    // Wry calls GetAvailableCoreWebView2BrowserVersionString. This also
    // works for a per-user installation without machine-wide registry keys.
    tauri::webview_version().is_ok_and(|v| !v.trim().is_empty() && v.trim() != "0.0.0.0")
}

fn install() -> std::io::Result<i32> {
    let tmp = tempfile::Builder::new()
        .prefix("quick-ask-webview2-")
        .tempdir()?;
    let path = tmp.path().join("MicrosoftEdgeWebview2Setup.exe");
    fs::write(&path, BOOTSTRAPPER)?;
    let status = Command::new(&path)
        .current_dir(tmp.path())
        .args(["/silent", "/install"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    Ok(status.code().unwrap_or(-1))
}

fn provision(
    mut ready: impl FnMut() -> bool,
    setup: impl FnOnce() -> std::io::Result<i32>,
    delay: impl Fn(),
) -> Result<(), String> {
    if ready() {
        return Ok(());
    }
    let code = setup().map_err(|e| format!("无法启动 Microsoft WebView2 安装程序（{e}）"))?;
    // Allow time for the loader to see the new version. The loader result
    // is authoritative even when another installer finished concurrently.
    for attempt in 0..6 {
        if attempt > 0 {
            delay();
        }
        if ready() {
            return Ok(());
        }
    }
    Err(format!("Microsoft Edge WebView2 仍不可用（安装程序返回 0x{:08X}）。请检查网络和安装权限，或手动安装 WebView2 Runtime 后重试。", code as u32))
}

pub fn ensure() -> Result<(), String> {
    provision(available, install, || {
        thread::sleep(Duration::from_millis(500))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_runtime_never_starts_a_download() {
        provision(|| true, || panic!("already installed"), || panic!()).unwrap();
    }

    #[test]
    fn missing_runtime_installs_once_then_rechecks() {
        let mut probes = 0;
        let mut installs = 0;
        provision(
            || {
                probes += 1;
                probes >= 3
            },
            || {
                installs += 1;
                Ok(0)
            },
            || {},
        )
        .unwrap();
        assert_eq!((probes, installs), (3, 1));
    }

    #[test]
    fn a_zero_exit_code_alone_is_not_success() {
        for code in [0, -1] {
            assert!(provision(|| false, || Ok(code), || {}).is_err());
        }
        assert!(provision(
            || false,
            || Err(std::io::ErrorKind::PermissionDenied.into()),
            || {}
        )
        .is_err());
    }
}
