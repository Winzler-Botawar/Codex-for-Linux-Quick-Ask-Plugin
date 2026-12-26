use crate::{hotkeys::Active, panel, Source};
use base64::{engine::general_purpose::STANDARD, Engine};
use gtk::{
    gdk::{self, prelude::*},
    glib,
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    rc::Rc,
    sync::mpsc,
    thread,
    time::Duration,
};
use tauri::AppHandle;

type Point = (i32, i32);
type Hit = (i32, i32, i32, i32, String);
const PROBE: &str = concat!(
    include_str!("selection_context.py"),
    "\n",
    include_str!("probe.py")
);
fn probe(pid: u32, mode: &str) -> Option<std::process::Child> {
    Command::new("/usr/bin/python3")
        .args(["-I", "-B", "-c", PROBE, &pid.to_string(), mode])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}
pub fn nearby(pid: u32, text: &str, (x, y): Point) -> Option<String> {
    let mut child = probe(pid, "text")?;
    writeln!(
        child.stdin.take()?,
        "{}",
        serde_json::json!({"text":text,"x":x,"y":y})
    )
    .ok()?;
    serde_json::from_slice(&child.wait_with_output().ok()?.stdout).ok()
}
pub fn pointer() -> Point {
    let (_, x, y) = gdk::Display::default()
        .unwrap()
        .default_seat()
        .unwrap()
        .pointer()
        .unwrap()
        .position();
    (x, y)
}
pub fn room((x, y): Point) -> gdk::Rectangle {
    gdk::Display::default()
        .unwrap()
        .monitor_at_point(x, y)
        .unwrap()
        .workarea()
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect(i32, i32, i32, i32);
impl Rect {
    fn clamp(self, w: i32, h: i32) -> Self {
        let x = self.0.clamp(0, w - 1);
        let y = self.1.clamp(0, h - 1);
        Rect(
            x,
            y,
            (self.0 + self.2).clamp(x + 1, w) - x,
            (self.1 + self.3).clamp(y + 1, h) - y,
        )
    }
    fn drag((x, y): Point, (a, b): Point) -> Self {
        Rect(x.min(a), y.min(b), (x - a).abs(), (y - b).abs())
    }
    fn contains(self, (x, y): Point) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
}
struct Area {
    start: Cell<Option<Point>>,
    cursor: Cell<Point>,
    hit: RefCell<Option<(Rect, String)>>,
    w: i32,
    h: i32,
}
impl Area {
    fn pick(&self) -> (Rect, String) {
        let p = self.cursor.get();
        if let Some(start) = self.start.get() {
            let r = Rect::drag(start, p);
            if r.2.max(r.3) > 5 {
                return (r.clamp(self.w, self.h), String::new());
            }
        }
        if let Some((r, label)) = &*self.hit.borrow() {
            if r.contains(p) {
                return (*r, label.clone());
            }
        }
        (
            Rect(p.0 - 150, p.1 - 70, 300, 140).clamp(self.w, self.h),
            String::new(),
        )
    }
}
thread_local! {static OVERLAY:RefCell<Option<gtk::Window>>=const{RefCell::new(None)};}
pub fn busy() -> bool {
    OVERLAY.with(|o| o.borrow().is_some())
}
fn dismiss() {
    if let Some(win) = OVERLAY.with(|o| o.take()) {
        if let Some(seat) = gdk::Display::default().unwrap().default_seat() {
            seat.ungrab()
        }
        win.hide();
        win.close()
    }
}
fn watch(
    win: &gtk::Window,
    tip: Option<gtk::Label>,
    area: Rc<Area>,
    pid: u32,
    origin: Point,
    scale: i32,
    keys: Option<std::sync::Arc<crate::hotkeys::Keys>>,
) {
    let (tx, rx) = mpsc::sync_channel::<Point>(1);
    let (otx, orx) = mpsc::channel();
    thread::spawn(move || {
        let Some(mut child) = probe(pid, "hover") else {
            return;
        };
        let mut writer = child.stdin.take().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        while let Ok((x, y)) = rx.recv() {
            if writeln!(
                writer,
                "{} {} {}",
                (origin.0 + x) * scale,
                (origin.1 + y) * scale,
                keys.as_ref().map_or(pid, |keys| keys.app_at_pointer())
            )
            .is_err()
            {
                break;
            }
            let Some(Ok(line)) = lines.next() else { break };
            if otx.send(serde_json::from_str::<Hit>(&line).ok()).is_err() {
                break;
            }
        }
        drop(writer);
        let _ = child.kill();
        let _ = child.wait();
    });
    let weak = win.downgrade();
    let mut last = None;
    glib::timeout_add_local(Duration::from_millis(70), move || {
        let Some(win) = weak.upgrade().filter(|w| w.is_visible()) else {
            return glib::ControlFlow::Break;
        };
        let p = area.cursor.get();
        if last != Some(p) && area.start.get().is_none() && tx.try_send(p).is_ok() {
            last = Some(p)
        }
        while let Ok(result) = orx.try_recv() {
            *area.hit.borrow_mut() = result.map(|(x, y, w, h, name)| {
                (
                    Rect(
                        x / scale - origin.0,
                        y / scale - origin.1,
                        w / scale,
                        h / scale,
                    )
                    .clamp(area.w, area.h),
                    name,
                )
            });
            if tip.is_none() {
                outline(&win, &area);
                continue;
            }
            if let Some(tip) = tip.as_ref().filter(|_| area.start.get().is_none()) {
                tip.set_text(if area.pick().1.is_empty() {
                    "单击选取附近区域     拖动框选     Esc 取消"
                } else {
                    "单击选中控件     拖动框选     Esc 取消"
                })
            }
            win.queue_draw()
        }
        glib::ControlFlow::Continue
    });
}
// The border is a shaped X window. The interior stays live and is never
// included in the window shape. Only the final rectangle is read on release.
fn outline(win: &gtk::Window, area: &Area) {
    use gtk::cairo::{RectangleInt, Region};
    let (r, _) = area.pick();
    let Rect(x, y, w, h) = r;
    let frame = Region::create_rectangle(&RectangleInt::new(x - 2, y - 2, w + 4, h + 4));
    let _ = frame.subtract_rectangle(&RectangleInt::new(x, y, w, h));
    win.shape_combine_region(Some(&frame));
    win.queue_draw();
}
fn help_cursor(display: &gdk::Display, scale: i32) -> Option<gdk::Cursor> {
    let bytes = glib::Bytes::from_static(include_bytes!("../icons/help-cursor.svg"));
    let input = gtk::gio::MemoryInputStream::from_bytes(&bytes);
    let size = 40 * scale;
    let pix = gdk_pixbuf::Pixbuf::from_stream_at_scale(
        &input,
        size,
        size,
        true,
        gtk::gio::Cancellable::NONE,
    )
    .ok();
    pix.map(|p| gdk::Cursor::from_pixbuf(display, &p, 3 * scale, 12 * scale))
        .or_else(|| gdk::Cursor::for_display(display, gdk::CursorType::QuestionArrow))
}
pub fn pick(app: AppHandle, allow_context: bool) {
    use tauri::Manager;
    let display = gdk::Display::default().unwrap();
    let root = gdk::Window::default_root_window();
    let scale = root.scale_factor().max(1);
    let (_, _, w, h) = root.geometry();
    let state = Rc::new(Area {
        start: Cell::new(None),
        cursor: Cell::new(pointer()),
        hit: RefCell::new(None),
        w,
        h,
    });
    let win = gtk::Window::new(gtk::WindowType::Popup);
    win.set_title("Quick Ask · 选取元素");
    win.set_type_hint(gdk::WindowTypeHint::Dnd);
    win.set_accept_focus(false);
    win.set_app_paintable(true);
    win.set_keep_above(true);
    win.set_default_size(w, h);
    win.move_(0, 0);
    win.add_events(
        gdk::EventMask::POINTER_MOTION_MASK
            | gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::KEY_PRESS_MASK,
    );
    win.connect_draw(|_, cr| {
        cr.set_source_rgb(0.05, 0.70, 0.56);
        let _ = cr.paint();
        glib::Propagation::Stop
    });
    let a = state.clone();
    win.connect_motion_notify_event(move |win, e| {
        let (x, y) = e.root();
        a.cursor.set((x as i32, y as i32));
        outline(win, &a);
        glib::Propagation::Stop
    });
    let a = state.clone();
    win.connect_button_press_event(move |win, e| {
        if e.button() != 1 {
            dismiss();
            return glib::Propagation::Stop;
        }
        let (x, y) = e.root();
        let p = (x as i32, y as i32);
        a.start.set(Some(p));
        a.cursor.set(p);
        outline(win, &a);
        glib::Propagation::Stop
    });
    let a = state.clone();
    let handle = app.clone();
    win.connect_button_release_event(move |win, e| {
        if e.button() != 1 || a.start.get().is_none() {
            return glib::Propagation::Stop;
        }
        let (x, y) = e.root();
        a.cursor.set((x as i32, y as i32));
        let (Rect(left, top, width, height), desc) = a.pick();
        outline(win, &a);
        gtk::prelude::WidgetExt::display(win).sync();
        if width < 3 || height < 3 {
            dismiss();
            return glib::Propagation::Stop;
        }
        let picture = root.pixbuf(left, top, width, height);
        dismiss();
        if let Some(crop) = picture {
            submit_crop(&handle, crop, desc, (x as i32, y as i32));
        } else {
            crate::notice(&handle, "无法读取所选区域")
        }
        glib::Propagation::Stop
    });
    win.connect_key_press_event(|_, e| {
        if e.keyval() == gdk::keys::constants::Escape {
            dismiss()
        }
        glib::Propagation::Stop
    });
    OVERLAY.with(|w| w.replace(Some(win.clone())));
    win.realize();
    win.input_shape_combine_region(Some(&gtk::cairo::Region::create()));
    outline(&win, &state);
    win.show_all();
    let seat = display.default_seat().unwrap();
    let cursor = help_cursor(&display, scale);
    let surface = win.window().unwrap();
    surface.set_cursor(cursor.as_ref());
    let weak = win.downgrade();
    let handle = app.clone();
    let mut n = 0;
    let grab = move || {
        seat.grab(
            &surface,
            gdk::SeatCapabilities::ALL,
            false,
            cursor.as_ref(),
            None,
            None,
        ) == gdk::GrabStatus::Success
    };
    if !grab() {
        glib::timeout_add_local(Duration::from_millis(25), move || {
            if !weak.upgrade().is_some_and(|w| w.is_visible()) || grab() {
                return glib::ControlFlow::Break;
            }
            n += 1;
            if n == 100 {
                dismiss();
                crate::notice(&handle, "未能进入选取模式，请松开快捷键后重试");
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
    if allow_context {
        let keys = app.state::<crate::Desk>().keys.clone();
        watch(&win, None, state, 0, (0, 0), scale, Some(keys));
    }
}

fn submit_crop(app: &AppHandle, mut crop: gdk_pixbuf::Pixbuf, desc: String, point: Point) {
    let (width, height) = (crop.width(), crop.height());
    let ratio = (2048.0 / f64::from(crop.width().max(crop.height()))).min(1.);
    if ratio < 1. {
        crop = crop
            .scale_simple(
                (f64::from(crop.width()) * ratio).max(1.) as i32,
                (f64::from(crop.height()) * ratio).max(1.) as i32,
                gdk_pixbuf::InterpType::Bilinear,
            )
            .unwrap_or(crop)
    }
    match crop.save_to_bufferv("png", &[("compression", "2")]) {
        Ok(buf) => panel(
            app,
            Source {
                image: STANDARD.encode(buf),
                text: String::new(),
                context: desc,
                name: format!("截图 · {} × {}", width, height),
            },
            point,
            false,
        ),
        Err(_) => crate::notice(app, "无法生成截图"),
    }
}
pub fn show(app: AppHandle, active: Active, allow_context: bool) {
    if busy() {
        dismiss();
        return;
    }
    let (mx, my) = pointer();
    let display = gdk::Display::default().unwrap();
    let geom = display.monitor_at_point(mx, my).unwrap().geometry();
    let (x, y, w, h) = (geom.x(), geom.y(), geom.width(), geom.height());
    let root = gdk::Window::default_root_window();
    let Some(image) = root.pixbuf(x, y, w, h) else {
        crate::notice(&app, "无法读取当前屏幕");
        return;
    };
    let scale = (image.width() / w).max(1);
    let state = Rc::new(Area {
        w,
        h,
        start: Cell::new(None),
        cursor: Cell::new((mx - x, my - y)),
        hit: RefCell::new(None),
    });
    let win = gtk::Window::new(gtk::WindowType::Popup);
    win.set_title("Quick Ask · 框选");
    win.set_decorated(false);
    win.set_keep_above(true);
    win.set_default_size(w, h);
    win.move_(x, y);
    win.set_app_paintable(true);
    win.add_events(
        gdk::EventMask::POINTER_MOTION_MASK
            | gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::KEY_PRESS_MASK,
    );
    let overlay = gtk::Overlay::new();
    let canvas = gtk::DrawingArea::new();
    overlay.add(&canvas);
    let tip = gtk::Label::new(Some("单击选取附近区域     拖动框选     Esc 取消"));
    tip.set_halign(gtk::Align::Center);
    tip.set_valign(gtk::Align::Start);
    tip.set_margin_top(24);
    let css = gtk::CssProvider::new();
    let _=css.load_from_data(b"label {background:#182c31;color:#f9fffe;font:14px Sans;padding:10px 19px;border-radius:18px;}");
    tip.style_context()
        .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    overlay.add_overlay(&tip);
    overlay.set_overlay_pass_through(&tip, true);
    win.add(&overlay);
    let state1 = state.clone();
    let img = image.clone();
    canvas.connect_draw(move |_, cr| {
        let (rect, _) = state1.pick();
        let Rect(x, y, w, h) = rect;
        let _ = cr.save();
        cr.scale(1. / scale as f64, 1. / scale as f64);
        cr.set_source_pixbuf(&img, 0., 0.);
        let _ = cr.paint();
        let _ = cr.restore();
        cr.set_source_rgba(0.01, 0.06, 0.09, 0.39);
        cr.rectangle(0., 0., state1.w as f64, state1.h as f64);
        cr.rectangle(x as f64, y as f64, w as f64, h as f64);
        cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
        let _ = cr.fill();
        cr.set_source_rgb(0.20, 0.92, 0.75);
        cr.set_line_width(2.);
        cr.rectangle(x as f64, y as f64, w as f64, h as f64);
        let _ = cr.stroke();
        glib::Propagation::Stop
    });
    let a = state.clone();
    let hover_tip = tip.clone();
    win.connect_motion_notify_event(move |win, e| {
        let (x, y) = e.position();
        a.cursor.set((x as i32, y as i32));
        let (r, desc) = a.pick();
        if a.start.get().is_some() {
            tip.set_text(&format!(
                "{} × {}    松开预览    Esc 取消",
                r.2 * scale,
                r.3 * scale
            ))
        } else if !desc.is_empty() {
            tip.set_text("单击选中控件     拖动框选     Esc 取消")
        } else {
            tip.set_text("单击选取附近区域     拖动框选     Esc 取消")
        }
        tip.set_valign(if y < 100. {
            gtk::Align::End
        } else {
            gtk::Align::Start
        });
        tip.set_margin_bottom(24);
        win.queue_draw();
        glib::Propagation::Stop
    });
    let a = state.clone();
    win.connect_button_press_event(move |_, e| {
        let (x, y) = e.position();
        if e.button() == 1 {
            a.start.set(Some((x as i32, y as i32)))
        } else {
            dismiss()
        }
        glib::Propagation::Stop
    });
    let a = state.clone();
    let pid = active.pid;
    win.connect_button_release_event(move |_, e| {
        if e.button() != 1 || a.start.get().is_none() {
            return glib::Propagation::Stop;
        }
        let (u, v) = e.position();
        a.cursor.set((u as i32, v as i32));
        let (Rect(left, top, width, height), desc) = a.pick();
        dismiss();
        if width < 3 || height < 3 {
            return glib::Propagation::Stop;
        }
        let crop = image.new_subpixbuf(left * scale, top * scale, width * scale, height * scale);
        submit_crop(&app, crop, desc, (x + u as i32, y + v as i32));
        glib::Propagation::Stop
    });
    win.connect_key_press_event(|_, e| {
        if e.keyval() == gdk::keys::constants::Escape {
            dismiss()
        };
        glib::Propagation::Stop
    });
    OVERLAY.with(|o| o.replace(Some(win.clone())));
    win.show_all();
    let seat = display.default_seat().unwrap();
    let cursor = gdk::Cursor::from_name(&display, "crosshair");
    let gwin = win.window().unwrap();
    gwin.set_cursor(cursor.as_ref());
    let mut tries = 0;
    let weak = win.downgrade();
    glib::timeout_add_local(Duration::from_millis(35), move || {
        if !weak.upgrade().is_some_and(|w| w.is_visible()) {
            return glib::ControlFlow::Break;
        }
        if seat.grab(
            &gwin,
            gdk::SeatCapabilities::ALL,
            false,
            cursor.as_ref(),
            None,
            None,
        ) == gdk::GrabStatus::Success
        {
            return glib::ControlFlow::Break;
        }
        tries += 1;
        if tries > 50 {
            dismiss();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    if allow_context && pid > 0 {
        watch(&win, Some(hover_tip), state, pid, (x, y), scale, None)
    }
}

#[test]
fn clips_reverse_drag() {
    assert_eq!(
        Rect::drag((85, 90), (-5, 30)).clamp(80, 110),
        Rect(0, 30, 80, 60)
    )
}
