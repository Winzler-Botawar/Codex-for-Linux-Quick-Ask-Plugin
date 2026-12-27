mod picker;
use crate::{hotkeys::Active, panel, Source};
use base64::{engine::general_purpose::STANDARD, Engine};
use gtk::{
    gdk::{self, prelude::*},
    glib,
    prelude::*,
};
pub use picker::pick;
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
    fn location(self, width: i32, height: i32) -> String {
        let Rect(x, y, w, h) = self;
        let px = 100.0 / width as f64;
        let py = 100.0 / height as f64;
        format!(
            "以整屏左上角为原点，选区横向范围为屏宽的 {:.2}% 至 {:.2}%，纵向范围为屏高的 {:.2}% 至 {:.2}%。",
            f64::from(x) * px,
            f64::from(x + w) * px,
            f64::from(y) * py,
            f64::from(y + h) * py,
        )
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
    fn drag(&self) -> Option<Rect> {
        let r = Rect::drag(self.start.get()?, self.cursor.get());
        (r.2.max(r.3) > 5).then(|| r.clamp(self.w, self.h))
    }
    fn pick(&self) -> Option<(Rect, String)> {
        if let Some(r) = self.drag() {
            return Some((r, String::new()));
        }
        self.hit
            .borrow()
            .as_ref()
            .filter(|(rect, _)| rect.contains(self.cursor.get()))
            .cloned()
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
fn watch(win: &gtk::Window, tip: gtk::Label, area: Rc<Area>, pid: u32, origin: Point) {
    let (tx, rx) = mpsc::sync_channel::<Point>(1);
    let (otx, orx) = mpsc::channel();
    thread::spawn(move || {
        let Some(mut child) = probe(pid, "hover") else {
            return;
        };
        let mut writer = child.stdin.take().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        while let Ok((x, y)) = rx.recv() {
            if writeln!(writer, "{} {} {}", origin.0 + x, origin.1 + y, pid).is_err() {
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
                    Rect(x - origin.0, y - origin.1, w, h).clamp(area.w, area.h),
                    name,
                )
            });
            if area.start.get().is_none() {
                tip.set_text(if area.pick().is_none() {
                    "拖动框选     Esc 取消"
                } else {
                    "单击选中控件     拖动框选     Esc 取消"
                })
            }
            win.queue_draw()
        }
        glib::ControlFlow::Continue
    });
}
fn encode_png(mut crop: gdk_pixbuf::Pixbuf) -> Result<String, glib::Error> {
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

    crop.save_to_bufferv("png", &[("compression", "2")])
        .map(|buf| STANDARD.encode(buf))
}

fn submit_crop(
    app: &AppHandle,
    crop: gdk_pixbuf::Pixbuf,
    desc: String,
    point: Point,
    full: Option<(gdk_pixbuf::Pixbuf, Rect)>,
) {
    let app = app.clone();
    // Release the temporary mouse grab before encoding large images.
    glib::idle_add_local_once(move || {
        let name = format!("截图 · {} × {}", crop.width(), crop.height());
        let Ok(image) = encode_png(crop) else {
            return crate::notice(&app, "无法生成选区截图");
        };
        let mut source = Source {
            image,
            name,
            context: desc,
            ..Source::default()
        };
        if let Some((screen, rect)) = full {
            let region = rect.location(screen.width(), screen.height());
            let Ok(png) = encode_png(screen) else {
                return crate::notice(&app, "无法生成整屏截图");
            };
            source.screen = png;
            source.region = region;
        }
        panel(&app, source, point, false);
    });
}

// A single clean monitor frame backs both the selection and its context.
// Selection borders and size hints exist only on the drawing surface.
struct Frame {
    image: gdk_pixbuf::Pixbuf,
    origin: Point,
    scale: i32,
    state: Rc<Area>,
}
impl Frame {
    fn capture((mx, my): Point) -> Option<Self> {
        let geom = gdk::Display::default()?
            .monitor_at_point(mx, my)?
            .geometry();
        let (x, y, w, h) = (geom.x(), geom.y(), geom.width(), geom.height());
        let root = gdk::Window::default_root_window();
        let image = root.pixbuf(x, y, w, h)?;
        let scale = (image.width() / w).max(1);
        let state = Rc::new(Area {
            w,
            h,
            start: Cell::new(None),
            cursor: Cell::new((mx - x, my - y)),
            hit: RefCell::new(None),
        });
        Some(Self {
            origin: (x, y),
            image,
            scale,
            state,
        })
    }
    fn local(&self, (x, y): Point) -> Point {
        (
            (x - self.origin.0).clamp(0, self.state.w),
            (y - self.origin.1).clamp(0, self.state.h),
        )
    }
    fn submit(&self, app: &AppHandle, rect: Rect, desc: String, point: Point, context: bool) {
        let Rect(x, y, w, h) = rect.clamp(self.state.w, self.state.h);
        if w < 3 || h < 3 {
            return;
        }
        let s = self.scale;
        let physical = Rect(x * s, y * s, w * s, h * s);
        let crop = self.image.new_subpixbuf(x * s, y * s, w * s, h * s);
        let full = context.then(|| (self.image.clone(), physical));
        submit_crop(app, crop, desc, point, full)
    }
}

struct View {
    frame: Frame,
    win: gtk::Window,
    tip: gtk::Label,
}
impl View {
    fn capture(point: Point) -> Option<Self> {
        let frame = Frame::capture(point)?;
        let (x, y) = frame.origin;
        let state = frame.state.clone();
        let (w, h) = (state.w, state.h);
        let scale = frame.scale;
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
        let tip = gtk::Label::new(Some("拖动框选     Esc 取消"));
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
        let img = frame.image.clone();
        canvas.connect_draw(move |_, cr| {
            let _ = cr.save();
            cr.scale(1. / scale as f64, 1. / scale as f64);
            cr.set_source_pixbuf(&img, 0., 0.);
            let _ = cr.paint();
            let _ = cr.restore();
            cr.set_source_rgba(0.01, 0.06, 0.09, 0.39);
            cr.rectangle(0., 0., state.w as f64, state.h as f64);
            let Some(Rect(x, y, w, h)) = state.drag() else {
                let _ = cr.fill();
                return glib::Propagation::Stop;
            };
            cr.rectangle(x as f64, y as f64, w as f64, h as f64);
            cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
            let _ = cr.fill();
            cr.set_source_rgb(0.05, 0.70, 0.56);
            cr.set_line_width(2.);
            cr.rectangle(x as f64, y as f64, w as f64, h as f64);
            let _ = cr.stroke();
            glib::Propagation::Stop
        });

        Some(Self { win, tip, frame })
    }
}

fn motion(win: &gtk::Window, tip: &gtk::Label, a: &Area, scale: i32, (x, y): Point) {
    if a.cursor.replace((x, y)) == (x, y) {
        return;
    }
    if let Some(r) = a.drag() {
        tip.set_text(&format!(
            "{} × {}    松开预览    Esc 取消",
            r.2 * scale,
            r.3 * scale
        ))
    } else if a.pick().is_some() {
        tip.set_text("单击选中控件     拖动框选     Esc 取消")
    } else {
        tip.set_text("拖动框选     Esc 取消")
    }
    tip.set_valign(if y < 100 {
        gtk::Align::End
    } else {
        gtk::Align::Start
    });
    tip.set_margin_bottom(24);

    win.queue_draw();
}

pub fn show(app: AppHandle, active: Active, allow_context: bool) {
    if busy() {
        return;
    }
    let Some(View { win, tip, frame }) = View::capture(pointer()) else {
        crate::notice(&app, "无法读取当前屏幕");
        return;
    };
    let display = gdk::Display::default().unwrap();
    let (x, y) = frame.origin;
    let scale = frame.scale;
    let state = frame.state.clone();
    let a = state.clone();
    let hover_tip = tip.clone();
    win.connect_motion_notify_event(move |win, e| {
        let (x, y) = e.position();
        motion(win, &tip, &a, scale, (x as i32, y as i32));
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
        let Some((rect, desc)) = a.pick() else {
            a.start.set(None);
            return glib::Propagation::Stop;
        };
        dismiss();
        frame.submit(
            &app,
            rect,
            desc,
            (x + u as i32, y + v as i32),
            allow_context,
        );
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
        watch(&win, hover_tip, state, pid, (x, y))
    }
}

#[test]
fn clips_reverse_drag() {
    assert_eq!(
        Rect::drag((85, 90), (-5, 30)).clamp(80, 110),
        Rect(0, 30, 80, 60)
    )
}
