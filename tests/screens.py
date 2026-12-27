"""Inspect the visible drag and actual outbound PNGs on the isolated X11 desktop."""
import base64
import http.server
import json
import threading

from smoke import *
from gi.repository import GdkPixbuf

cfg = base / 'config/quick-ask-desktop/settings.json'
requests = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        requests.append(body['messages'][0]['content'])
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(b'{"choices":[{"message":{"content":"OK"}}]}')


def decode(url):
    prefix = 'data:image/png;base64,'
    assert url.startswith(prefix)
    loader = GdkPixbuf.PixbufLoader.new()
    loader.write(base64.b64decode(url[len(prefix):], validate=True))
    loader.close()
    return loader.get_pixbuf()


def desktop():
    return Gdk.pixbuf_get_from_window(Gdk.get_default_root_window(), 0, 0, 1240, 860)


def pixels(pix):
    # GdkPixbuf subregions retain their parent's rowstride even when copied.
    data, stride = pix.get_pixels(), pix.get_rowstride()
    width = pix.get_width() * pix.get_n_channels()
    return b''.join(data[i:i+width] for i in range(0, len(data), stride))


def outlined(pix, top):
    # Check near the midpoint of each side, tolerating inside/outside strokes.
    data, stride, step = pix.get_pixels(), pix.get_rowstride(), pix.get_n_channels()
    def teal(x, y):
        i = y * stride + x * step
        return all(abs(a - b) <= 4 for a, b in zip(data[i:i+3], (13, 179, 143)))
    return [any(teal(x + dx, y + dy) for dx in range(-3, 4) for dy in range(-3, 4))
            for x, y in [(132, 253), (484, 253), (308, top), (308, 336)]]


def paint_markers(final):
    # Independent GTK images, one inside the selection and one to its right.
    colors = [0xBD414BFF, 0x3556C3FF]
    for marker, color in zip(markers, colors if final else colors[::-1]):
        pix = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, False, 8, 52, 32)
        pix.fill(color)
        marker.set_from_pixbuf(pix)
    wait(.18)


def check_drag(full, force=False, opt_out=False, cancel=False):
    # Drag up from blank space, or down from inside the selectable entry.
    top = 145 if force else 170
    start, finish = ((132, top), (484, 336)) if force else ((132, 336), (484, top))
    move(*start)
    # Record the desired clean frame, then change it before Q. Only restore
    # those colors after the pointer stops moving, while the button is down.
    paint_markers(True)
    reference = desktop()
    paint_markers(False)
    before = desktop()
    key(50, 133, 24)
    wait(.6)
    hover = desktop()
    assert badge() and not any(outlined(hover, top)) and not wins()
    assert bytes((13, 179, 143)) * 8 not in hover.get_pixels(), 'unexpected hover outline'
    if force:
        xt.XTestFakeKeyEvent(display, 37, 1, 0)  # Ctrl, after entering Q.
        x.XSync(display, 0)
    try:
        native_drag(start, finish)
        held = desktop()
        assert all(outlined(held, top)) and not wins(), 'missing drag outline'
        paint_markers(True)
        updated = desktop()
        assert all(outlined(updated, top)) and not wins(), 'outline lost on redraw'
        for area in [(145, 220, 280, 98), (505, 220, 192, 98)]:
            old, initial, live, target = [pixels(p.new_subpixbuf(*area))
                                          for p in (before, held, updated, reference)]
            assert initial == old and live == target and live != initial, ('frozen area', area)
        if cancel:
            key(9)
    finally:
        mouse(0)
        if force:
            xt.XTestFakeKeyEvent(display, 37, 0, 0)
            x.XSync(display, 0)
    wait(.5)
    paint_markers(False)  # Sending later must retain the frame at mouse-up.
    wait(.75)
    assert not any(outlined(desktop(), top)) and not badge()
    if cancel:
        assert not wins() and not requests
        return
    assert len(wins()) == 1, wins()
    _, _, left, panel_y = wins()[0]
    assert not requests, 'selection sent a request before submit'
    if opt_out:
        click(left + 238, panel_y + 62)
    click(left + 54, panel_y + 17)
    wait(.85)
    assert len(requests) == 1
    images = [decode(item['image_url']['url']) for item in requests.pop()
              if item['type'] == 'image_url']
    expected = [(352, 336 - top)] + ([(1240, 860)] if full else [])
    sizes = [(p.get_width(), p.get_height()) for p in images]
    assert sizes == expected, (force, opt_out, sizes)
    crop = reference.new_subpixbuf(132, top, 352, 336 - top)
    assert pixels(images[0]) == pixels(crop), 'stale, dirty or shifted crop'
    if full:
        assert pixels(images[1]) == pixels(reference), 'stale or dirty monitor capture'
    key(9)
    wait(.5)


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
try:
    settings = Gtk.Settings.get_default()
    settings.set_property('gtk-cursor-blink', False)
    settings.set_property('gtk-enable-animations', False)
    window, field = fixture()
    window.set_focus(None)
    row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, homogeneous=True)
    markers = [Gtk.Image(), Gtk.Image()]
    for marker in markers:
        row.pack_start(marker, True, True, 0)
    window.get_child().pack_start(row, False, False, 0)
    row.show_all()
    for enabled in (True, False):
        cfg.write_text(json.dumps({'provider': 'api', 'model': 'Demo', 'context': enabled,
                                   'endpoint': f'http://127.0.0.1:{server.server_port}/v1'}))
        app = launch()
        try:
            wait(1)
            for force in (False, True):
                check_drag(enabled, force=force)
            if enabled:
                check_drag(False, opt_out=True)
                check_drag(True, cancel=True)
        finally:
            end(app)
finally:
    server.shutdown()
    server.server_close()
    cfg.unlink(missing_ok=True)
print('PASS live Q and Ctrl drags, clean mouse-up PNGs in order, cancellation and opt-outs')
