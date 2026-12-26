//! A tiny click-through glyph beside the pointer. The target application
//! retains its actual cursor, including the text caret and its hotspot.
use gtk::{cairo, gdk, glib, prelude::*};

const WIDTH: i32 = 10;
const HEIGHT: i32 = 12;

fn draw(cr: &cairo::Context) {
    cr.set_line_cap(cairo::LineCap::Round);
    // Draw the halo first, then the ink, with the same path for both.
    for (shade, width) in [(1.0, 3.7), (0.08, 1.8)] {
        cr.set_source_rgb(shade, shade, shade);
        cr.set_line_width(width);
        cr.move_to(2.4, 3.8);
        cr.curve_to(2.7, 1.2, 7.6, 1.2, 7.6, 3.8);
        cr.curve_to(7.6, 5.6, 5.0, 5.5, 5.0, 7.0);
        let _ = cr.stroke();
        cr.arc(5.0, 10.0, width / 2.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    }
}

pub fn create() -> gtk::Window {
    let win = gtk::Window::new(gtk::WindowType::Popup);
    win.set_title("Quick Ask · ?");
    win.set_type_hint(gdk::WindowTypeHint::Dnd);
    win.set_decorated(false);
    win.set_accept_focus(false);
    win.set_focus_on_map(false);
    win.set_keep_above(true);
    win.set_app_paintable(true);
    win.set_default_size(WIDTH, HEIGHT);

    let visual = WidgetExt::screen(&win)
        .filter(|s| s.is_composited())
        .and_then(|s| s.rgba_visual());
    if let Some(ref rgba) = visual {
        win.set_visual(Some(rgba));
    }
    win.connect_draw(|_, cr| {
        cr.set_operator(cairo::Operator::Clear);
        let _ = cr.paint();
        cr.set_operator(cairo::Operator::Over);
        draw(cr);
        glib::Propagation::Stop
    });
    win.realize();
    if visual.is_none() {
        // Without a compositor, use the glyph's alpha as the X11 window shape.
        let mask = cairo::ImageSurface::create(cairo::Format::A8, WIDTH, HEIGHT).unwrap();
        draw(&cairo::Context::new(&mask).unwrap());
        win.shape_combine_region(mask.create_region().as_ref());
    }
    win.input_shape_combine_region(Some(&cairo::Region::create()));
    win
}
