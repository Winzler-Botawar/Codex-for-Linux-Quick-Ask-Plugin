//! All OS coordinates are physical pixels, including negative monitor origins.
use crate::{Source, Window};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    imageops, ImageEncoder, RgbImage,
};
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::GetCursorPos,
    },
};

pub use super::picker::{busy, pick};
pub type Point = (i32, i32);

pub fn pointer() -> Point {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);
impl Rect {
    fn from(r: RECT) -> Self {
        Self(r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
    pub fn clip(self, other: Rect) -> Option<Rect> {
        let x = self.0.max(other.0);
        let y = self.1.max(other.1);
        let w = (self.0 + self.2).min(other.0 + other.2) - x;
        let h = (self.1 + self.3).min(other.1 + other.3) - y;
        (w > 0 && h > 0).then_some(Rect(x, y, w, h))
    }
    pub fn drag(self, start: Point, end: Point) -> Rect {
        let clamp = |(x, y): Point| {
            (
                x.clamp(self.0, self.0 + self.2),
                y.clamp(self.1, self.1 + self.3),
            )
        };
        let (x, y) = clamp(start);
        let (a, b) = clamp(end);
        Rect(x.min(a), y.min(b), (x - a).abs(), (y - b).abs())
    }
    fn location(self, screen: Rect) -> String {
        let x = self.0 - screen.0;
        let y = self.1 - screen.1;
        let px = 100. / f64::from(screen.2);
        let py = 100. / f64::from(screen.3);
        format!("以整屏左上角为原点，选区横向范围为屏宽的 {:.2}% 至 {:.2}%，纵向范围为屏高的 {:.2}% 至 {:.2}%。",
            f64::from(x)*px, f64::from(x+self.2)*px, f64::from(y)*py, f64::from(y+self.3)*py)
    }
}

pub struct Monitor {
    pub bounds: Rect,
    pub work: Rect,
    pub scale: f64,
}
impl Monitor {
    pub fn at((x, y): Point) -> Option<Self> {
        unsafe {
            let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(m, &mut info) == 0 {
                return None;
            }
            let (mut dx, mut dy) = (96, 96);
            if GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
                dx = 96;
            }
            Some(Self {
                bounds: Rect::from(info.rcMonitor),
                work: Rect::from(info.rcWork),
                scale: f64::from(dx.max(96)) / 96.,
            })
        }
    }
    pub fn px(&self, v: i32) -> i32 {
        (f64::from(v) * self.scale).round() as i32
    }
    fn layout(&self, (mut x, mut y): Point, w: i32, h: i32, initial: bool) -> Rect {
        let Rect(left, top, width, height) = self.work;
        let (w, h) = (self.px(w).min(width), self.px(h).min((height - 14).max(1)));
        if initial {
            x += self.px(16);
            y += if y + self.px(18) + h < top + height {
                self.px(16)
            } else {
                -h - self.px(12)
            };
        }
        Rect(
            x.min(left + width - w - 6).max(left),
            y.min(top + height - h - 6).max(top),
            w,
            h,
        )
    }
}

pub fn place(
    window: &Window,
    point: Point,
    width: i32,
    height: i32,
    initial: bool,
) -> Result<(), String> {
    let m = Monitor::at(point).ok_or("无法定位显示器")?;
    let Rect(x, y, w, h) = m.layout(point, width, height, initial);
    window
        .set_position(tauri::PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())?;
    window
        .set_size(tauri::PhysicalSize::new(w as u32, h as u32))
        .map_err(|e| e.to_string())?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    // Exclude the transparent space between the two compact buttons from hit testing.
    unsafe {
        let round = |x, y, right, bottom, r| CreateRoundRectRgn(x, y, right + 1, bottom + 1, r, r);
        let region = if width == 324 {
            let base = round(0, m.px(40), w, h, m.px(44));
            for (l, r) in [(0, 108), (192, 324)] {
                let button = round(m.px(l), 0, m.px(r), m.px(34), m.px(20));
                CombineRgn(base, base, button, RGN_OR);
                DeleteObject(button);
            }
            base
        } else {
            round(0, 0, w, h, m.px(32))
        };
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
    Ok(())
}

fn grab(Rect(x, y, w, h): Rect) -> Option<RgbImage> {
    if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 64_000_000 {
        return None;
    }
    // A top-down 32-bit DIB avoids the alignment padding of 24-bit rows.
    let mut buf = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let mut ok = false;
        if !dc.is_null() && !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            let copied = BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
            SelectObject(dc, old);
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            ok = copied != 0
                && GetDIBits(
                    dc,
                    bitmap,
                    0,
                    h as u32,
                    buf.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                ) == h;
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        ReleaseDC(null_mut(), screen);
        if !ok {
            return None;
        }
    }
    for i in 0..(w * h) as usize {
        let (r, g, b) = (buf[i * 4 + 2], buf[i * 4 + 1], buf[i * 4]);
        buf[3 * i..3 * i + 3].copy_from_slice(&[r, g, b]);
    }
    buf.truncate((w * h * 3) as usize);
    RgbImage::from_raw(w as u32, h as u32, buf)
}
fn encode(image: &RgbImage) -> Option<String> {
    let mut bytes = Vec::new();
    let longest = image.width().max(image.height());
    let small;
    let img = if longest > 2048 {
        let scale = |v: u32| (v * 2048 / longest).max(1);
        small = imageops::resize(
            image,
            scale(image.width()),
            scale(image.height()),
            imageops::FilterType::Triangle,
        );
        &small
    } else {
        image
    };
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Sub)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    Some(STANDARD.encode(bytes))
}

fn source(img: &RgbImage, context: String) -> Option<Source> {
    Some(Source {
        name: format!("截图 · {} × {}", img.width(), img.height()),
        image: encode(img)?,
        context,
        ..Source::default()
    })
}

pub fn screenshot(m: &Monitor, rect: Rect, context: bool) -> Option<Source> {
    if rect.2 < 5 || rect.3 < 5 {
        return None;
    }
    if !context {
        return source(&grab(rect)?, String::new());
    }
    // Derive both attachments from exactly one frame.
    let screen = grab(m.bounds)?;
    let crop = imageops::crop_imm(
        &screen,
        (rect.0 - m.bounds.0) as u32,
        (rect.1 - m.bounds.1) as u32,
        rect.2 as u32,
        rect.3 as u32,
    )
    .to_image();
    let mut src = source(&crop, String::new())?;
    src.screen = encode(&screen)?;
    src.region = rect.location(m.bounds);
    Some(src)
}

pub fn control(m: &Monitor, (x, y): Point, hit: Option<(Rect, String)>) -> Option<Source> {
    if let Some((rect, desc)) = hit {
        return source(&grab(m.bounds.clip(rect)?)?, desc);
    }
    let (a, b) = (m.px(280), m.px(140));
    let rect = m.bounds.clip(Rect(x - a, y - b, 2 * a, 2 * b))?;
    let sample = grab(rect)?;
    let (l, t, w, h) = crate::visual::detect_bytes(
        sample.as_raw(),
        (rect.2, rect.3),
        3,
        rect.2 as usize * 3,
        x - rect.0,
        y - rect.1,
    )?;
    let crop = imageops::crop_imm(&sample, l as u32, t as u32, w as u32, h as u32).to_image();
    source(&crop, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_drag_and_dpi() {
        let screen = Rect(-1920, -100, 1920, 1080);
        assert_eq!(
            screen.drag((-100, 50), (-2000, -150)),
            Rect(-1920, -100, 1820, 150)
        );
        assert_eq!(
            screen.drag((-150, 50), (800, 450)),
            Rect(-150, 50, 150, 400)
        );
        assert!(Rect(-960, 440, 960, 540)
            .location(screen)
            .contains("50.00% 至 100.00%"));
        let m = Monitor {
            bounds: screen,
            work: Rect(-1920, -100, 1920, 1040),
            scale: 1.5,
        };
        assert_eq!(
            m.layout((-2, 936), 324, 84, true),
            Rect(-492, 792, 486, 126)
        );
        assert_eq!(
            m.layout((-492, 792), 400, 460, false),
            Rect(-606, 244, 600, 690)
        );
    }
    #[test]
    fn png_long_side_limit() {
        let png = encode(&RgbImage::new(3200, 100)).unwrap();
        let img = image::load_from_memory(&STANDARD.decode(png).unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (2048, 64));
    }
}
