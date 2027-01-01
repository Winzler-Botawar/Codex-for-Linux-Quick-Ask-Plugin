//! Q uses the desktop's own pointer and text selection. The only visible
//! window during pointing is the tiny, input-transparent question mark.
use super::{gdk, glib, probe, submit_crop, Hit, Monitor, Outline, Point, Rect, BUSY};
use crate::{badge, panel, Desk, Source};
use gtk::{gdk::prelude::*, prelude::*};
use std::{
    io::Write,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use x11rb::{
    connection::Connection,
    protocol::{
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{
            Allow, AtomEnum, ButtonIndex, ConnectionExt, EventMask, GrabMode, KeyButMask, Window,
        },
        Event,
    },
    rust_connection::RustConnection,
    CURRENT_TIME, NONE,
};

#[derive(Default, serde::Deserialize)]
struct Target {
    hit: Option<Hit>,
    selectable: bool,
    protected: bool,
}

fn inspect(pid: u32, (x, y): Point) -> mpsc::Receiver<Target> {
    let (send, recv) = mpsc::channel();
    if pid != 0 {
        thread::spawn(move || {
            let Some(mut child) = probe(pid, "pick") else {
                return;
            };
            if let Some(mut stdin) = child.stdin.take() {
                let _ = writeln!(stdin, "{x} {y} {pid}");
            }
            if let Ok(output) = child.wait_with_output() {
                if let Ok(hit) = serde_json::from_slice(&output.stdout) {
                    let _ = send.send(hit);
                }
            }
        });
    }
    recv
}

// A temporary connection makes every grab local to one invocation. Dropping
// it releases the grabs on success, cancellation and every error path.
struct Input {
    conn: RustConnection,
    root: Window,
}

type Error = Box<dyn std::error::Error>;
impl Input {
    fn open() -> Result<Self, Error> {
        let (conn, screen) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen].root;
        let _ = conn.xfixes_query_version(5, 0)?.reply();
        let lo = conn.setup().min_keycode;
        let map = conn
            .get_keyboard_mapping(lo, conn.setup().max_keycode - lo + 1)?
            .reply()?;
        let escape = lo
            + map
                .keysyms
                .chunks(map.keysyms_per_keycode as usize)
                .position(|syms| syms[0] == 0xff1b)
                .ok_or("缺少 Esc 键")? as u8;
        // After entering Quick Ask, Ctrl+drag can start a screenshot over
        // selectable text. Escape and right click still cancel while held.
        for lock in [0u16, 2, 16, 18, 4, 6, 20, 22] {
            conn.grab_key(
                false,
                root,
                lock.into(),
                escape,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )?
            .check()?;
            for button in [ButtonIndex::M1, ButtonIndex::M3] {
                // Freeze only the initial press, until we know whether to
                // replay it natively or consume it as a control selection.
                conn.grab_button(
                    false,
                    root,
                    EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE,
                    GrabMode::SYNC,
                    GrabMode::ASYNC,
                    NONE,
                    NONE,
                    button,
                    lock.into(),
                )?
                .check()?;
            }
        }
        Ok(Self { conn, root })
    }
    fn cursor_is_text(&self) -> bool {
        let Some(c) = self
            .conn
            .xfixes_get_cursor_image_and_name()
            .ok()
            .and_then(|v| v.reply().ok())
        else {
            return false;
        };
        if matches!(
            c.name.as_slice(),
            b"text" | b"xterm" | b"vertical-text" | b"ibeam"
        ) {
            return true;
        }
        // Some clients use unnamed custom I-beams. Check their actual ink
        // rather than assuming a particular cursor theme or nominal size.
        if !c.name.is_empty() || c.width == 0 {
            return false;
        }
        let (mut left, mut top, mut right, mut bottom) = (c.width, c.height, 0, 0);
        for (i, &pixel) in c.cursor_image.iter().enumerate() {
            if pixel >> 24 < 100 {
                continue;
            }
            let x = (i % c.width as usize) as u16;
            let y = (i / c.width as usize) as u16;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        bottom > top + 6
            && right > left
            && right - left < (bottom - top) * 2 / 3
            && (left + right).abs_diff(2 * c.xhot) <= 4
            && (top + bottom).abs_diff(2 * c.yhot) <= 4
    }
    fn route(&self, native: bool) -> Result<(), Error> {
        if native {
            // Only observe PRIMARY during this one shortcut-initiated text gesture.
            // Subscribe before replaying the press. Dropping Input unsubscribes.
            self.conn.xfixes_select_selection_input(
                self.root,
                AtomEnum::PRIMARY.into(),
                SelectionEventMask::SET_SELECTION_OWNER,
            )?;
        }
        self.conn.allow_events(
            if native {
                Allow::REPLAY_POINTER
            } else {
                Allow::ASYNC_POINTER
            },
            CURRENT_TIME,
        )?;
        self.conn.flush()?;
        Ok(())
    }
}

struct Press {
    start: Point,
    pid: u32,
    selection_owner: Window,
    at: Instant,
    result: mpsc::Receiver<Target>,
    target: Option<Target>,
    native: Option<bool>,
    release: Option<(Point, Instant)>,
}

enum Selection {
    Text(u32, Window, Point, Point),
    Control(Option<Hit>, Point),
    Screenshot(Point, Point),
    Cancel,
}
struct Picker {
    input: Input,
    badge: gtk::Window,
    scale: i32,
    last: Option<Point>,
    press: Option<Press>,
    drag: Option<Outline>,
    context: bool,
    invalid_clicks: u8,
}
impl Picker {
    /// Keep the picker armed after the first click that produced no usable
    /// selection. The next invalid click cancels the invocation and releases
    /// the temporary pointer grab.
    fn retry_invalid_click(&mut self) -> bool {
        if keep_after_invalid_click(&mut self.invalid_clicks) {
            self.press = None;
            self.drag = None;
            self.last = None;
            true
        } else {
            false
        }
    }

    fn update(&mut self, desk: &Desk) -> Result<Option<Selection>, Error> {
        let logical = |x: i16, y: i16| (i32::from(x) / self.scale, i32::from(y) / self.scale);
        while let Some(event) = self.input.conn.poll_for_event()? {
            match event {
                Event::KeyPress(_) => return Ok(Some(Selection::Cancel)),
                Event::ButtonPress(b) if b.detail != 1 || self.press.is_some() => {
                    self.input.route(false)?;
                    return Ok(Some(Selection::Cancel));
                }
                Event::ButtonPress(b) => {
                    self.badge.hide();
                    let start = logical(b.root_x, b.root_y);
                    let pid = desk.keys.app_at_pointer();
                    let result = inspect(if self.context { pid } else { 0 }, start);
                    let native = if b.state.contains(KeyButMask::CONTROL) {
                        Some(false)
                    } else {
                        self.input.cursor_is_text().then_some(true)
                    };
                    if let Some(route) = native {
                        self.input.route(route)?
                    }
                    self.press = Some(Press {
                        start,
                        pid,
                        selection_owner: NONE,
                        at: Instant::now(),
                        result,
                        target: None,
                        native,
                        release: None,
                    });
                }
                Event::XfixesSelectionNotify(e) => {
                    if let Some(p) = self.press.as_mut() {
                        p.selection_owner = e.owner;
                    }
                }
                Event::ButtonRelease(b) => {
                    if let Some(p) = self.press.as_mut() {
                        p.release = Some((logical(b.root_x, b.root_y), Instant::now()));
                    }
                }
                _ => (),
            }
        }
        let Some(p) = self.press.as_mut() else {
            let pos = super::pointer();
            if self.last != Some(pos) {
                let a = gdk::Display::default()
                    .unwrap()
                    .monitor_at_point(pos.0, pos.1)
                    .unwrap()
                    .geometry();
                let x = if pos.0 + 18 >= a.x() + a.width() {
                    pos.0 - 14
                } else {
                    pos.0 + 8
                };
                self.badge.move_(x, (pos.1 - 10).max(a.y()));
                if self.last.is_none() {
                    self.badge.show_all()
                }
                self.last = Some(pos);
            }
            return Ok(None);
        };
        if p.target.is_none() {
            p.target = match p.result.try_recv() {
                Ok(hit) => Some(hit),
                Err(mpsc::TryRecvError::Disconnected) => Some(Target::default()),
                Err(_) if p.at.elapsed() >= Duration::from_millis(380) => Some(Target::default()),
                Err(_) => None,
            };
        }
        // Never stall the desktop waiting for an unresponsive accessibility
        // provider. An I-beam is replayed immediately, even without AT-SPI.
        if p.native.is_none() && (p.target.is_some() || p.at.elapsed() >= Duration::from_millis(85))
        {
            let native = p
                .target
                .as_ref()
                .is_some_and(|t| t.selectable && !t.protected);
            self.input.route(native)?;
            p.native = Some(native);
        }
        if let Some(native) = p.native.filter(|_| p.release.is_none()) {
            let q = self.input.conn.query_pointer(self.input.root)?.reply()?;
            let point = logical(q.root_x, q.root_y);
            let held = q.mask.contains(KeyButMask::BUTTON1);
            if native && !held {
                p.release = Some((point, Instant::now()));
            } else if !native && held && !p.target.as_ref().is_some_and(|t| t.protected) {
                let drag = Rect::drag(p.start, point);
                if self.drag.is_none() && drag.2.max(drag.3) > 5 {
                    self.drag = Some(Outline::new(p.start).ok_or("无法显示选区")?);
                }
                if let Some(outline) = &mut self.drag {
                    outline.update(p.start, point);
                }
            }
        }
        let (Some((end, released)), Some(target)) = (p.release, p.target.as_ref()) else {
            return Ok(None);
        };
        if target.protected {
            return Ok(Some(Selection::Cancel));
        }
        let drag = Rect::drag(p.start, end);
        if p.native == Some(true) {
            if released.elapsed() < Duration::from_millis(95) {
                return Ok(None);
            }
            if p.selection_owner != NONE && desk.keys.selection_matches(p.pid, p.selection_owner) {
                return Ok(Some(Selection::Text(
                    p.pid,
                    p.selection_owner,
                    p.start,
                    end,
                )));
            }
            // A failed text gesture should never become a screenshot of a
            // neighboring control, nor should it reuse the previous PRIMARY.
            if drag.2.max(drag.3) > 4 || target.hit.is_none() {
                if self.retry_invalid_click() {
                    return Ok(None);
                }
                return Ok(Some(Selection::Cancel));
            }
        } else if self.drag.is_some() || drag.2.max(drag.3) > 5 {
            return Ok(Some(if drag.2 >= 5 && drag.3 >= 5 {
                Selection::Screenshot(p.start, end)
            } else {
                Selection::Cancel
            }));
        }
        Ok(Some(Selection::Control(target.hit.clone(), p.start)))
    }
}

fn keep_after_invalid_click(clicks: &mut u8) -> bool {
    if *clicks == 0 {
        *clicks = 1;
        true
    } else {
        false
    }
}

pub fn pick(app: AppHandle, context: bool) {
    if super::busy() {
        return;
    }
    let input = match Input::open() {
        Ok(input) => input,
        Err(e) => {
            crate::notice(&app, &format!("无法进入点选模式：{e}"));
            return;
        }
    };
    let badge = badge::create();
    BUSY.set(true);
    let scale = gdk::Window::default_root_window().scale_factor().max(1);
    let mut picker = Picker {
        input,
        badge,
        scale,
        last: None,
        press: None,
        drag: None,
        context,
        invalid_clicks: 0,
    };
    glib::timeout_add_local(Duration::from_millis(9), move || {
        let d = app.state::<Desk>();
        let done = match picker.update(&d) {
            Ok(None) => return glib::ControlFlow::Continue,
            Ok(Some(selection)) => selection,
            Err(e) => {
                eprintln!("Quick Ask: {e}");
                Selection::Cancel
            }
        };
        match done {
            Selection::Screenshot(start, end) => {
                picker.badge.hide();
                picker.badge.close();
                drop(picker.drag.take());
                // Unmap all decorations, then give the compositor (or the exposed
                // X11 clients) a redraw before the single read at mouse-up.
                if let Some(display) = gdk::Display::default() {
                    display.sync();
                }
                let handle = app.clone();
                glib::timeout_add_local_once(Duration::from_millis(35), move || {
                    BUSY.set(false);
                    if let Some(monitor) = Monitor::at(start) {
                        monitor.submit(&handle, start, end, context);
                    } else {
                        crate::notice(&handle, "无法读取当前屏幕");
                    }
                });
                return glib::ControlFlow::Break;
            }
            Selection::Text(pid, owner, start, end) => {
                picker.badge.hide();
                picker.badge.close();
                drop(picker.drag.take());
                selected(&app, pid, owner, start, end, context)
            }
            Selection::Control(hit, point) => {
                // Hide the badge while reading the desktop so it cannot be
                // included in a control crop. Keep its window alive if this
                // click did not produce a usable target and the picker remains
                // armed for the second attempt.
                picker.badge.hide();
                if !control(&app, hit, point) && picker.retry_invalid_click() {
                    return glib::ControlFlow::Continue;
                }
                picker.badge.close();
                drop(picker.drag.take());
            }
            Selection::Cancel => {
                picker.badge.hide();
                picker.badge.close();
                drop(picker.drag.take());
            }
        }
        BUSY.set(false);
        glib::ControlFlow::Break
    });
}

fn selected(app: &AppHandle, pid: u32, owner: Window, start: Point, end: Point, context: bool) {
    let app = app.clone();
    gtk::Clipboard::get(&gdk::SELECTION_PRIMARY).request_text(move |_, txt| {
        let text: String = txt.unwrap_or("").trim().chars().take(12000).collect();
        if text.is_empty() || !app.state::<Desk>().keys.selection_matches(pid, owner) {
            return;
        }
        thread::spawn(move || {
            let context = if context {
                super::nearby(pid, &text, start).unwrap_or_default()
            } else {
                String::new()
            };
            let source = Source {
                text,
                context,
                name: "已选文字".into(),
                ..Source::default()
            };
            glib::idle_add_once(move || panel(&app, source, end));
        });
    });
}

fn control(app: &AppHandle, hit: Option<Hit>, point: Point) -> bool {
    let root = gdk::Window::default_root_window();
    let (_, _, w, h) = root.geometry();
    let (crop, desc) = if let Some((x, y, bw, bh, desc)) = hit {
        let Rect(x, y, w, h) = Rect(x, y, bw, bh).clamp(w, h);
        (root.pixbuf(x, y, w, h), desc)
    } else {
        // No accessible control. Look for distinct local edges only after
        // the click, and never hand the entire analysis sample to the panel.
        let (x, y) = point;
        let monitor = gdk::Display::default()
            .unwrap()
            .monitor_at_point(x, y)
            .unwrap()
            .geometry();
        let left = (x - 280).max(monitor.x());
        let top = (y - 140).max(monitor.y());
        let width = (x + 280).min(monitor.x() + monitor.width()) - left;
        let height = (y + 140).min(monitor.y() + monitor.height()) - top;
        let Some(local) = root.pixbuf(left, top, width, height) else {
            return false;
        };
        let scale = root.scale_factor().max(1);
        let Some((l, t, w, h)) =
            crate::visual::detect(&local, (x - left) * scale, (y - top) * scale)
        else {
            return false;
        };
        (Some(local.new_subpixbuf(l, t, w, h)), String::new())
    };
    if let Some(crop) = crop {
        submit_crop(app, crop, desc, point, None);
        true
    } else {
        false
    }
}

#[test]
fn first_invalid_click_keeps_picker_armed() {
    let mut clicks = 0;
    assert!(keep_after_invalid_click(&mut clicks));
    assert_eq!(clicks, 1);
    assert!(!keep_after_invalid_click(&mut clicks));
}
