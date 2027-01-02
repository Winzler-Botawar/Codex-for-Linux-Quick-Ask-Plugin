//! Query only the target of a completed gesture. COM runs on a bounded worker
//! outside the hook thread. Never synthesize Ctrl+C or inspect the clipboard.
use super::capture::{Point, Rect};
use crate::Source;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use windows::Win32::{Foundation::POINT, System::Com::*, UI::Accessibility::*};

#[derive(Default)]
pub struct Target {
    pub protected: bool,
    pub hit: Option<(Rect, String)>,
    pub text: Option<Source>,
}

pub fn inspect(start: Point, end: Option<Point>, context: bool) -> Target {
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    if ACTIVE.fetch_add(1, Ordering::Relaxed) >= 3 {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        return Target {
            protected: true,
            ..Default::default()
        };
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut target = Target::default();
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                if let Ok(api) =
                    CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                {
                    read(&api, &mut target, start, end, context);
                }
                CoUninitialize();
            }
        }
        if !target.protected && target.text.is_none() {
            if let Some(end) = end {
                target.text = edit_selection(start, end, context);
            }
        }
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        let _ = tx.send(target);
    });
    rx.recv_timeout(Duration::from_millis(850))
        .unwrap_or(Target {
            protected: true,
            ..Default::default()
        })
}
fn point((x, y): Point) -> POINT {
    POINT { x, y }
}

#[allow(non_upper_case_globals)] // Names of UIA_* constants in the Windows SDK.
unsafe fn read(
    api: &IUIAutomation,
    target: &mut Target,
    start: Point,
    end: Option<Point>,
    context: bool,
) {
    let Ok(mut node) = api.ElementFromPoint(point(start)) else {
        return;
    };
    let Ok(walker) = api.ControlViewWalker() else {
        return;
    };
    for _ in 0..9 {
        if node.CurrentIsPassword().is_ok_and(|v| v.as_bool()) {
            *target = Target {
                protected: true,
                ..Default::default()
            };
            return;
        }
        if let Some(end) = end {
            if let Ok(pattern) =
                node.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            {
                if let Some(selection) = selected(&pattern, start, end, context) {
                    target.text = Some(selection);
                    return;
                }
            }
        } else if let (Ok(kind), Ok(bounds)) =
            (node.CurrentControlType(), node.CurrentBoundingRectangle())
        {
            let control = matches!(
                kind,
                UIA_ButtonControlTypeId
                    | UIA_CheckBoxControlTypeId
                    | UIA_ComboBoxControlTypeId
                    | UIA_HyperlinkControlTypeId
                    | UIA_MenuItemControlTypeId
                    | UIA_RadioButtonControlTypeId
                    | UIA_SliderControlTypeId
                    | UIA_SpinnerControlTypeId
                    | UIA_TabItemControlTypeId
                    | UIA_TreeItemControlTypeId
                    | UIA_SplitButtonControlTypeId
                    | UIA_ListItemControlTypeId
            );
            let visual = matches!(
                kind,
                UIA_TextControlTypeId
                    | UIA_ImageControlTypeId
                    | UIA_EditControlTypeId
                    | UIA_ProgressBarControlTypeId
                    | UIA_DataItemControlTypeId
            );
            let (w, h) = (
                bounds.right.saturating_sub(bounds.left),
                bounds.bottom.saturating_sub(bounds.top),
            );
            if (control || (visual && target.hit.is_none()))
                && (3..=4096).contains(&w)
                && (3..=1080).contains(&h)
                && w * h <= 1160 * 720
                && (bounds.left..bounds.right).contains(&start.0)
                && (bounds.top..bounds.bottom).contains(&start.1)
            {
                let desc = if context {
                    [
                        node.CurrentLocalizedControlType(),
                        node.CurrentName(),
                        node.CurrentHelpText(),
                    ]
                    .into_iter()
                    .flatten()
                    .map(|v| v.to_string().chars().take(120).collect::<String>())
                    .filter(|v| !v.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ")
                } else {
                    String::new()
                };
                target.hit = Some((Rect(bounds.left, bounds.top, w, h), desc));
                if control {
                    return;
                }
            }
        }
        let Ok(parent) = walker.GetParentElement(&node) else {
            break;
        };
        node = parent;
    }
}

// Reject stale selections elsewhere in the document. RangeFromPoint reports
// insertion points, which may be one character either side of a glyph.
unsafe fn selected(
    pattern: &IUIAutomationTextPattern,
    start: Point,
    end: Point,
    context: bool,
) -> Option<Source> {
    let range = pattern.GetSelection().ok()?.GetElement(0).ok()?;
    let first = TextPatternRangeEndpoint_Start;
    let last = TextPatternRangeEndpoint_End;
    if range.CompareEndpoints(first, &range, last).ok()? == 0 {
        return None;
    }
    let expanded = range.Clone().ok()?;
    let _ = expanded.MoveEndpointByUnit(first, TextUnit_Character, -2);
    let _ = expanded.MoveEndpointByUnit(last, TextUnit_Character, 2);
    for p in [start, end] {
        let at = pattern.RangeFromPoint(point(p)).ok()?;
        if expanded.CompareEndpoints(first, &at, first).ok()? > 0
            || expanded.CompareEndpoints(last, &at, first).ok()? < 0
        {
            return None;
        }
    }
    let text = range.GetText(12000).ok()?.to_string().trim().to_string();
    if text.is_empty() {
        return None;
    }
    let nearby = if context {
        let _ = expanded.MoveEndpointByUnit(first, TextUnit_Character, -1000);
        let _ = expanded.MoveEndpointByUnit(last, TextUnit_Character, 1000);
        expanded
            .GetText(3200)
            .ok()
            .map(|v| v.to_string())
            .filter(|v| v.trim() != text)
            .unwrap_or_default()
    } else {
        String::new()
    };
    Some(Source {
        text,
        context: nearby,
        name: "已选文字".into(),
        ..Default::default()
    })
}

// Some classic Win32 EDIT controls expose only ValuePattern. Verify the
// focused control, both drag endpoints and the selection before/after reading.
// System messages are marshalled by Windows. Cap each wait and the UTF-16 buffer.
fn edit_selection(start: Point, end: Point, context: bool) -> Option<Source> {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::ScreenToClient,
        UI::{
            Controls::{EM_CHARFROMPOS, EM_GETPASSWORDCHAR, EM_GETSEL},
            WindowsAndMessaging::*,
        },
    };
    let pos = |(x, y)| POINT { x, y };
    unsafe {
        let hwnd = WindowFromPoint(pos(start));
        if hwnd.is_null() {
            return None;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if !String::from_utf16_lossy(&class[..n as usize]).eq_ignore_ascii_case("edit")
            || GetWindowLongW(hwnd, GWL_STYLE) & ES_PASSWORD != 0
        {
            return None;
        }
        let thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info) == 0 || info.hwndFocus != hwnd {
            return None;
        }
        let send = |msg, w, l| {
            let mut result = 0usize;
            (SendMessageTimeoutW(
                hwnd,
                msg,
                w,
                l,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                80,
                &mut result,
            ) != 0)
                .then_some(result)
        };
        if send(EM_GETPASSWORDCHAR, 0, 0)? != 0 {
            return None;
        }
        let sel = send(EM_GETSEL, 0, 0)?;
        let (a, b) = (sel & 65535, (sel >> 16) & 65535);
        if a >= b {
            return None;
        }
        for p in [start, end] {
            let mut q = pos(p);
            if ScreenToClient(hwnd, &mut q) == 0 {
                return None;
            }
            let l = (q.x as u16 as isize) | ((q.y as u16 as isize) << 16);
            let index = send(EM_CHARFROMPOS, 0, l)? & 65535;
            if index.abs_diff(a).min(index.abs_diff(b)) > 2 {
                return None;
            }
        }
        let mut buf = vec![0u16; b + if context { 1001 } else { 1 }];
        let n = send(WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize)?;
        if n < b || n >= buf.len() || send(EM_GETSEL, 0, 0)? != sel {
            return None;
        }
        let text = String::from_utf16_lossy(&buf[a..b.min(a + 12000)])
            .trim()
            .to_owned();
        if text.is_empty() {
            return None;
        }
        let nearby = if context && (a != 0 || n > b) {
            String::from_utf16_lossy(&buf[a.saturating_sub(1000)..n])
                .chars()
                .take(3200)
                .collect()
        } else {
            String::new()
        };
        Some(Source {
            text,
            context: nearby,
            name: "已选文字".into(),
            ..Default::default()
        })
    }
}
