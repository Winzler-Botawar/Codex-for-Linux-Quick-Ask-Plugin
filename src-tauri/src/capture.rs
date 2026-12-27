mod picker;
use crate::{panel, Source};
use base64::{engine::general_purpose::STANDARD, Engine};
use gtk::{
    cairo,
    gdk::{self, prelude::*},
    glib,
    prelude::*,
};
pub use picker::pick;
use std::{
    cell::Cell,
    io::Write,
    process::{Command, Stdio},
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
}
thread_local! {static BUSY: Cell<bool> = const { Cell::new(false) };}
pub fn busy() -> bool {
    BUSY.get()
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

// The outline and the final crop are clipped to the starting display.
struct Monitor {
    bounds: gdk::Rectangle,
    scale: i32,
}
impl Monitor {
    fn at((x, y): Point) -> Option<Self> {
        let monitor = gdk::Display::default()?.monitor_at_point(x, y)?;
        Some(Self {
            bounds: monitor.geometry(),
            scale: gdk::Window::default_root_window().scale_factor().max(1),
        })
    }
    fn selection(&self, start: Point, end: Point) -> Rect {
        let b = &self.bounds;
        let local = |(x, y): Point| {
            (
                (x - b.x()).clamp(0, b.width()),
                (y - b.y()).clamp(0, b.height()),
            )
        };
        Rect::drag(local(start), local(end))
    }
    fn submit(&self, app: &AppHandle, start: Point, end: Point, context: bool) {
        let b = &self.bounds;
        let Rect(x, y, w, h) = self.selection(start, end);
        if w < 5 || h < 5 {
            return;
        }
        let root = gdk::Window::default_root_window();
        let (crop, screen) = if context {
            // Read just once to keep moving content in sync across the two images.
            let Some(image) = root.pixbuf(b.x(), b.y(), b.width(), b.height()) else {
                return crate::notice(app, "无法读取当前屏幕");
            };
            let s = self.scale;
            let physical = Rect(x * s, y * s, w * s, h * s);
            let crop = image.new_subpixbuf(x * s, y * s, w * s, h * s);
            (crop, Some((image, physical)))
        } else {
            let Some(crop) = root.pixbuf(b.x() + x, b.y() + y, w, h) else {
                return crate::notice(app, "无法读取截图选区");
            };
            (crop, None)
        };
        submit_crop(app, crop, String::new(), end, screen)
    }
}

// X Shape leaves the underlying desktop live even without a compositor.
fn border(Rect(x, y, w, h): Rect) -> cairo::Region {
    use cairo::RectangleInt as R;
    if w.max(h) <= 5 {
        return cairo::Region::create();
    }
    let (w, h) = (w.max(2), h.max(2));
    cairo::Region::create_rectangles(&[
        R::new(x, y, w, 2),
        R::new(x, y + h - 2, w, 2),
        R::new(x, y, 2, h),
        R::new(x + w - 2, y, 2, h),
    ])
}

fn popup(title: &str) -> gtk::Window {
    let win = gtk::Window::new(gtk::WindowType::Popup);
    win.set_title(title);
    win.set_type_hint(gdk::WindowTypeHint::Dnd);
    win.set_decorated(false);
    win.set_accept_focus(false);
    win.set_focus_on_map(false);
    win.set_keep_above(true);
    win.set_app_paintable(true);
    if let Some(visual) = WidgetExt::screen(&win)
        .filter(|screen| screen.is_composited())
        .and_then(|screen| screen.rgba_visual())
    {
        win.set_visual(Some(&visual));
    }
    win
}

struct Outline {
    monitor: Monitor,
    win: gtk::Window,
    tip: gtk::Window,
    workarea: gdk::Rectangle,
    label: gtk::Label,
    last: Option<Rect>,
}
impl Outline {
    const WIDTH: i32 = 252;
    const HEIGHT: i32 = 38;

    fn new(start: Point) -> Option<Self> {
        let monitor = Monitor::at(start)?;
        let b = &monitor.bounds;
        let win = popup("Quick Ask · 框选");
        win.set_default_size(b.width(), b.height());
        win.move_(b.x(), b.y());
        win.connect_draw(|_, cr| {
            cr.set_source_rgb(0.05, 0.70, 0.56);
            let _ = cr.paint();
            glib::Propagation::Stop
        });
        let tip = popup("Quick Ask · 尺寸");
        let label = gtk::Label::new(None);
        let css = gtk::CssProvider::new();
        let _ = css.load_from_data(
            b"label {background:#182c31;color:#f9fffe;font:14px Sans;padding:0 12px;}",
        );
        label
            .style_context()
            .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        tip.add(&label);
        tip.set_default_size(Self::WIDTH, Self::HEIGHT);
        for w in [&win, &tip] {
            w.realize();
            w.input_shape_combine_region(Some(&cairo::Region::create()));
        }
        // Clip the label's own window, also on non-RGBA desktops.
        let mask =
            cairo::ImageSurface::create(cairo::Format::A8, Self::WIDTH, Self::HEIGHT).ok()?;
        let cr = cairo::Context::new(&mask).ok()?;
        let r = Self::HEIGHT as f64 / 2.0;
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_width(2.0 * r);
        cr.move_to(r, r);
        cr.line_to(Self::WIDTH as f64 - r, r);
        let _ = cr.stroke();
        tip.shape_combine_region(mask.create_region().as_ref());
        Some(Self {
            monitor,
            win,
            tip,
            workarea: room(start),
            label,
            last: None,
        })
    }
    fn update(&mut self, start: Point, end: Point) {
        let rect = self.monitor.selection(start, end);
        if self.last.replace(rect) == Some(rect) {
            return;
        }
        self.win.shape_combine_region(Some(&border(rect)));
        self.win.show();
        let Rect(_, y, w, h) = rect;
        if w.max(h) <= 5 {
            self.tip.hide();
            return;
        }
        let s = self.monitor.scale;
        self.label
            .set_text(&format!("{} × {}    松开预览    Esc 取消", w * s, h * s));
        let area = &self.workarea;
        let left = area.x() + (area.width() - Self::WIDTH) / 2;
        let bottom = area.y() + area.height() - Self::HEIGHT - 16;
        let top =
            if self.monitor.bounds.y() + y <= area.y() + Self::HEIGHT + 24 && end.1 < bottom - 10 {
                bottom
            } else {
                area.y() + 16
            };
        self.tip.move_(left, top);
        self.tip.show_all();
    }
}
impl Drop for Outline {
    fn drop(&mut self) {
        for w in [&self.win, &self.tip] {
            w.hide();
            w.close();
        }
    }
}

#[test]
fn outline_leaves_the_desktop_visible() {
    let region = border(Rect(25, 110, 190, 62));
    assert!(region.contains_point(25, 128) && region.contains_point(151, 171));
    assert!(!region.contains_point(50, 150) && !region.contains_point(24, 111));
    assert!(border(Rect(80, 20, 1, 2)).is_empty());
}

#[test]
fn clips_reverse_drag() {
    let m = Monitor {
        bounds: gdk::Rectangle::new(800, 100, 80, 110),
        scale: 2,
    };
    assert_eq!(m.selection((872, 190), (730, 130)), Rect(0, 30, 72, 60));
    assert_eq!(m.selection((800, 100), (900, 300)), Rect(0, 0, 80, 110));
}
