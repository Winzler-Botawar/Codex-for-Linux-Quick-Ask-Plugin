//! Two no-activate, click-through windows. The outline has a hollow region,
//! so dragging never covers the desktop with a frozen screenshot.
use super::{
    capture::{Monitor, Point, Rect},
    wide,
};
use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

unsafe extern "system" fn paint(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != WM_PAINT {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let mut text = [0u16; 96];
    let n = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
    let brush = CreateSolidBrush(if n > 1 { 0x302619 } else { 0x8cb10b });
    FillRect(dc, &r, brush);
    DeleteObject(brush);
    if n > 0 {
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0xffffff);
        let mut lf = LOGFONTW {
            lfHeight: -(r.bottom * if n == 1 { 75 } else { 48 } / 100),
            lfWeight: 600,
            ..Default::default()
        };
        let face = wide("Microsoft YaHei UI");
        lf.lfFaceName[..face.len()].copy_from_slice(&face);
        let font = CreateFontIndirectW(&lf);
        let old = SelectObject(dc, font);
        DrawTextW(
            dc,
            text.as_ptr(),
            n,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
    EndPaint(hwnd, &ps);
    0
}

struct Popup(HWND);
impl Popup {
    fn new() -> Option<Self> {
        unsafe {
            let class = wide("QuickAskPickerOverlay");
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                hInstance: instance,
                lpfnWndProc: Some(paint),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return None;
            }
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            Some(Self(hwnd))
        }
    }
    fn hide(&self) {
        unsafe {
            ShowWindow(self.0, SW_HIDE);
        }
    }
    fn show(&self, Rect(x, y, w, h): Rect, text: &str, thickness: i32) {
        unsafe {
            let region = if thickness == 0 {
                CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h)
            } else {
                let outer = CreateRectRgn(0, 0, w, h);
                if w > 2 * thickness && h > 2 * thickness {
                    let inner = CreateRectRgn(thickness, thickness, w - thickness, h - thickness);
                    CombineRgn(outer, outer, inner, RGN_DIFF);
                    DeleteObject(inner);
                }
                outer
            };
            if SetWindowRgn(self.0, region, 0) == 0 {
                DeleteObject(region);
            }
            SetWindowTextW(self.0, wide(text).as_ptr());
            SetWindowPos(
                self.0,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.0, null(), 0);
            UpdateWindow(self.0);
        }
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

pub struct Overlay {
    label: Popup,
    border: Popup,
    last: Option<Point>,
    last_rect: Option<Rect>,
}
impl Overlay {
    pub fn new() -> Option<Self> {
        Some(Self {
            label: Popup::new()?,
            border: Popup::new()?,
            last: None,
            last_rect: None,
        })
    }
    pub fn hide(&mut self) {
        self.label.hide();
        self.border.hide();
        self.last = None;
        self.last_rect = None;
    }
    pub fn badge(&mut self, p: Point) {
        if self.last.replace(p) == Some(p) {
            return;
        }
        let Some(m) = Monitor::at(p) else { return };
        let Rect(x, y, w, h) = m.bounds;
        let d = m.px(18);
        let left = if p.0 + m.px(30) < x + w {
            p.0 + m.px(10)
        } else {
            p.0 - m.px(24)
        };
        self.label.show(
            Rect(left, (p.1 - m.px(16)).clamp(y, (y + h - d).max(y)), d, d),
            "?",
            0,
        );
    }
    pub fn outline(&mut self, m: &Monitor, rect: Rect) {
        if self.last_rect.replace(rect) == Some(rect) {
            return;
        }
        let Rect(x, y, w, h) = rect;
        if w.max(h) < 5 {
            self.hide();
            return;
        }
        self.border
            .show(Rect(x, y, w.max(2), h.max(2)), "", m.px(2));
        let Rect(l, t, width, height) = m.work;
        let (a, b) = (m.px(248), m.px(34));
        let top = if y < t + b + 20 {
            t + height - b - 16
        } else {
            t + 16
        };
        self.label.show(
            Rect(l + (width - a) / 2, top, a, b),
            &format!("{w} × {h}    松开预览    Esc 取消"),
            0,
        );
    }
}
