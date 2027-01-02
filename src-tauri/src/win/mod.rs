//! Native Windows integration. No additional background service is required.
mod accessibility;
pub mod capture;
pub mod cli;
pub mod hotkeys;
mod overlay;
mod picker;
#[cfg(feature = "webview2-bootstrapper")]
pub mod runtime;

use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::{null, null_mut},
    thread,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, LocalFree, ERROR_ALREADY_EXISTS},
    Security::Cryptography::*,
    System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// One auto-reset event per command. No socket, arbitrary arguments or payload
// ever cross the single-instance boundary. Local\ scopes events to this session.
pub struct Control(Vec<OwnedHandle>);
const ACTIONS: [&str; 3] = ["--ask", "--quit", "--settings"];

impl Control {
    pub fn start(action: &str, dir: &Path) -> io::Result<Option<Self>> {
        use sha2::{Digest, Sha256};
        let id = Sha256::digest(dir.as_os_str().as_encoded_bytes());
        let mut handles = Vec::new();
        let mut existing = false;
        for command in ACTIONS {
            let name = wide(&format!(r"Local\QuickAsk-{id:x}{command}"));
            unsafe {
                let event = CreateEventW(null(), 0, 0, name.as_ptr());
                if event.is_null() {
                    return Err(io::Error::last_os_error());
                }
                // The last event is created after all other commands are ready.
                existing = GetLastError() == ERROR_ALREADY_EXISTS;
                handles.push(OwnedHandle::from_raw_handle(event));
            }
        }
        if existing {
            if let Some(i) = ACTIONS.iter().position(|c| *c == action) {
                if unsafe { SetEvent(handles[i].as_raw_handle()) } == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            return Ok(None);
        }
        Ok((action != "--quit").then_some(Self(handles)))
    }

    pub fn listen(self, app: tauri::AppHandle) {
        thread::spawn(move || {
            let events: Vec<_> = self.0.iter().map(AsRawHandle::as_raw_handle).collect();
            loop {
                let index = unsafe {
                    WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, INFINITE)
                };
                let Some(cmd) = ACTIONS.get(index as usize) else {
                    break;
                };
                crate::dispatch(&app, cmd);
            }
        });
    }
}

// The release executable has no console for startup or WebView errors.
pub fn show_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            wide("Quick Ask").as_ptr(),
            MB_ICONERROR | MB_OK,
        );
    }
}

pub fn open_url(url: &str) -> bool {
    let url = wide(url);
    unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}

const PREFIX: &str = "dpapi:";
fn crypt(input: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| "密钥长度无效")?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err("Windows 无法处理当前账户的密钥".into());
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(bytes)
    }
}
pub fn protect(token: &str) -> Result<String, String> {
    if token.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "{PREFIX}{}",
        STANDARD.encode(crypt(token.as_bytes(), true)?)
    ))
}
pub fn unprotect(token: &str) -> Result<String, String> {
    if token.is_empty() {
        return Ok(String::new());
    }
    let raw = STANDARD
        .decode(token.strip_prefix(PREFIX).ok_or("密钥格式无效")?)
        .map_err(|_| "密钥格式无效")?;
    String::from_utf8(crypt(&raw, false)?).map_err(|_| "密钥内容无效".into())
}

pub fn save_settings(bytes: &[u8], enabled: bool) -> Result<(), String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    const ITEM: &str = "QuickAskDesktop";
    let path = crate::config::dir().join("settings.json");
    let run = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("无法访问登录启动设置：{e}"))?
        .0;
    let old = match run.get_raw_value(ITEM) {
        Ok(value) => Some(value),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = format!(r#""{}" --tray"#, exe.display());
        run.set_value(ITEM, &command)
            .map_err(|e| format!("无法开启登录启动：{e}"))?;
    } else if old.is_some() {
        run.delete_value(ITEM)
            .map_err(|e| format!("无法关闭登录启动：{e}"))?;
    }
    crate::config::atomic(&path, bytes).inspect_err(|_| {
        if let Some(value) = old {
            let _ = run.set_raw_value(ITEM, &value);
        } else if enabled {
            let _ = run.delete_value(ITEM);
        }
    })
}

#[test]
fn credentials_round_trip_under_current_user() {
    let key = "qa-test-中文-key";
    let protected = protect(key).unwrap();
    assert!(!protected.contains(key));
    assert_eq!(unprotect(&protected).unwrap(), key);
    assert!(unprotect("dpapi:!").is_err());
    assert_eq!(protect("").unwrap(), "");
}
