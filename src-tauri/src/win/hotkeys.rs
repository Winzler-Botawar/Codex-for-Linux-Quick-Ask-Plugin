use crate::{quick_ask, Config};
use std::{
    ptr::null_mut,
    sync::{mpsc, Arc},
    thread,
    time::Duration,
};
use tauri::AppHandle;
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

type Binding = (u32, u32);
fn parse(input: &str) -> Result<Binding, String> {
    let mut mask = 0;
    let mut key = None;
    for part in input.split('+').map(str::trim) {
        let bit = match part {
            "Win" => MOD_WIN,
            "Ctrl" => MOD_CONTROL,
            "Alt" => MOD_ALT,
            "Shift" => MOD_SHIFT,
            p if p.len() == 1 && p.as_bytes()[0].is_ascii_alphabetic() && key.is_none() => {
                key = Some(u32::from(p.as_bytes()[0].to_ascii_uppercase()));
                continue;
            }
            _ => return Err("请使用组合键和一个英文字母".into()),
        };
        if mask & bit != 0 {
            return Err("修饰键重复".into());
        }
        mask |= bit;
    }
    if mask & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
        return Err("请加上 Win、Ctrl 或 Alt".into());
    }
    Ok((mask | MOD_NOREPEAT, key.ok_or("请使用一个英文字母")?))
}

enum Action {
    Bind(Binding, mpsc::Sender<bool>),
    Listen(AppHandle),
}
pub struct Keys {
    thread_id: u32,
    sender: mpsc::Sender<Action>,
}
const WAKE: u32 = WM_APP + 1;
impl Keys {
    pub fn new() -> Result<Arc<Self>, String> {
        let (sender, rx) = mpsc::channel();
        let (ready, wait) = mpsc::channel();
        // Registration, rebinding and cleanup must all run on the same thread.
        thread::spawn(move || unsafe {
            let mut msg = MSG::default();
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
            let mut app = None;
            let mut binding = None;
            let mut id = 1;
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                match msg.message {
                    WM_HOTKEY if msg.wParam == id as usize => {
                        if let Some(ref app) = app {
                            quick_ask(app);
                        }
                    }
                    WAKE => {
                        for action in rx.try_iter() {
                            match action {
                                Action::Listen(handle) => app = Some(handle),
                                Action::Bind(key, reply) => {
                                    if binding == Some(key) {
                                        let _ = reply.send(true);
                                        continue;
                                    }
                                    let next = 3 - id;
                                    let ok = RegisterHotKey(null_mut(), next, key.0, key.1) != 0;
                                    if ok {
                                        if binding.is_some() {
                                            UnregisterHotKey(null_mut(), id);
                                        }
                                        id = next;
                                        binding = Some(key);
                                    }
                                    let _ = reply.send(ok);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if binding.is_some() {
                UnregisterHotKey(null_mut(), id);
            }
        });
        let thread_id = wait.recv().map_err(|_| "无法启动快捷键线程")?;
        Ok(Arc::new(Self { thread_id, sender }))
    }
    fn post(&self, action: Action) -> Result<(), String> {
        self.sender.send(action).map_err(|_| "快捷键线程已退出")?;
        if unsafe { PostThreadMessageW(self.thread_id, WAKE, 0, 0) } == 0 {
            return Err("无法通知快捷键线程".into());
        }
        Ok(())
    }
    pub fn set(&self, c: &Config) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.post(Action::Bind(parse(&c.ask_key)?, tx))?;
        if !rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "快捷键注册超时")?
        {
            return Err(format!("{} 已被占用，请换一组快捷键", c.ask_key));
        }
        Ok(())
    }
    pub fn listen(&self, app: AppHandle) {
        let _ = self.post(Action::Listen(app));
    }
    pub fn cleanup(&self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
    }
}

#[test]
fn shortcut_syntax() {
    assert_eq!(
        parse("Shift+Win+Q").unwrap(),
        (MOD_SHIFT | MOD_WIN | MOD_NOREPEAT, 81)
    );
    assert_eq!(
        parse("Ctrl+Alt+q").unwrap(),
        (MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 81)
    );
    for bad in [
        "A",
        "Shift+Q",
        "Ctrl",
        "Ctrl+Win+Win+J",
        "Win+Q+Q",
        "Alt+F1",
    ] {
        assert!(parse(bad).is_err());
    }
}
