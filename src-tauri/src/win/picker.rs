//! Only the one-shot picker installs hooks. Its message pump never waits for
//! accessibility, network I/O, or image encoding while a hook is installed.
use super::{
    accessibility,
    capture::{self, Monitor, Point},
    overlay::Overlay,
};
use crate::{notice, panel, Source};
use std::{
    cell::Cell,
    mem::size_of,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use tauri::AppHandle;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::DwmFlush,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static BUSY: AtomicBool = AtomicBool::new(false);
pub fn busy() -> bool {
    BUSY.load(Ordering::Acquire)
}

#[derive(Clone, Copy)]
struct Press {
    start: Point,
    native: bool,
}
#[derive(Clone, Copy, Default)]
enum State {
    #[default]
    Armed,
    Down(Press),
    Done(Press, Point),
    RightDown,
    Cancelled,
}
thread_local! {static INPUT: Cell<State>=const {Cell::new(State::Armed)};}

unsafe fn text_cursor() -> bool {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    GetCursorInfo(&mut info) != 0
        && info.flags == CURSOR_SHOWING
        && info.hCursor == LoadCursorW(null_mut(), IDC_IBEAM)
}
unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let p = (*(l as *const MSLLHOOKSTRUCT)).pt;
        let pos = (p.x, p.y);
        match (w as u32, INPUT.get()) {
            (WM_RBUTTONDOWN, _) => {
                INPUT.set(State::RightDown);
                return 1;
            }
            (WM_RBUTTONUP, State::RightDown) => {
                INPUT.set(State::Cancelled);
                return 1;
            }
            (WM_LBUTTONDOWN, State::Armed) => {
                let native = GetAsyncKeyState(VK_CONTROL as i32) >= 0 && text_cursor();
                INPUT.set(State::Down(Press { start: pos, native }));
                if !native {
                    return 1;
                }
            }
            (WM_LBUTTONUP, State::Down(press)) => {
                INPUT.set(State::Done(press, pos));
                if !press.native {
                    return 1;
                }
            }
            _ => {}
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(w as u32, WM_KEYDOWN | WM_SYSKEYDOWN)
        && (*(l as *const KBDLLHOOKSTRUCT)).vkCode == u32::from(VK_ESCAPE)
    {
        INPUT.set(State::Cancelled);
        return 1;
    }
    CallNextHookEx(null_mut(), code, w, l)
}
struct Hooks {
    mouse: HHOOK,
    keyboard: HHOOK,
    timer: usize,
}
impl Hooks {
    fn new() -> Result<Self, &'static str> {
        INPUT.set(State::Armed);
        unsafe {
            let module = GetModuleHandleW(null());
            let hooks = Self {
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0),
                keyboard: SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0),
                timer: SetTimer(null_mut(), 0, 10, None),
            };
            if hooks.mouse.is_null() || hooks.keyboard.is_null() || hooks.timer == 0 {
                return Err("无法启动 Windows 选取，请检查系统权限");
            }
            Ok(hooks)
        }
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            if !self.mouse.is_null() {
                UnhookWindowsHookEx(self.mouse);
            }
            if !self.keyboard.is_null() {
                UnhookWindowsHookEx(self.keyboard);
            }
            if self.timer != 0 {
                KillTimer(null_mut(), self.timer);
            }
        }
    }
}

fn gesture() -> Result<Option<(Press, Point)>, &'static str> {
    let mut overlay = Overlay::new().ok_or("无法创建 Windows 选区边框")?;
    let _hooks = Hooks::new()?;
    let until = Instant::now() + Duration::from_secs(60);
    let mut monitor = None;
    let mut msg = MSG::default();
    overlay.badge(capture::pointer());
    while Instant::now() < until {
        unsafe {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        match INPUT.get() {
            State::Armed => overlay.badge(capture::pointer()),
            State::Down(press) => {
                if monitor.is_none() {
                    overlay.hide();
                    monitor = Monitor::at(press.start);
                }
                if !press.native {
                    if let Some(m) = &monitor {
                        overlay.outline(m, m.bounds.drag(press.start, capture::pointer()));
                    }
                }
            }
            State::Done(press, end) => return Ok(Some((press, end))),
            State::RightDown => overlay.hide(),
            State::Cancelled => break,
        }
    }
    Ok(None)
}

fn run(context: bool) -> Result<Option<(Source, Point)>, &'static str> {
    for _ in 0..2 {
        let Some((press, end)) = gesture()? else {
            return Ok(None);
        };
        // Hooks and windows have been released. Wait for the compositor to
        // present the unobstructed frame before reading any pixels.
        unsafe {
            DwmFlush();
        }
        let start = press.start;
        let m = Monitor::at(start).ok_or("无法定位选区所在屏幕")?;
        let rect = m.bounds.drag(start, end);
        if rect.2.max(rect.3) > 4 {
            if press.native {
                thread::sleep(Duration::from_millis(75));
                let target = accessibility::inspect(start, Some(end), context);
                if target.protected {
                    return Ok(None);
                }
                if let Some(text) = target.text {
                    return Ok(Some((text, end)));
                }
                continue;
            }
            if rect.2 < 5 || rect.3 < 5 {
                return Ok(None);
            }
            let src = capture::screenshot(&m, rect, context).ok_or("无法生成截图，请重试")?;
            let anchor = (
                end.0.clamp(m.bounds.0, m.bounds.0 + m.bounds.2 - 1),
                end.1.clamp(m.bounds.1, m.bounds.1 + m.bounds.3 - 1),
            );
            return Ok(Some((src, anchor)));
        }
        let target = accessibility::inspect(start, None, context);
        if target.protected {
            return Ok(None);
        }
        if let Some(src) = capture::control(&m, start, target.hit) {
            return Ok(Some((src, end)));
        }
    }
    Ok(None)
}
pub fn pick(app: AppHandle, context: bool) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let result = run(context);
    BUSY.store(false, Ordering::Release);
    match result {
        Ok(Some((src, p))) => panel(&app, src, p),
        Ok(None) => {}
        Err(e) => notice(&app, e),
    }
}
