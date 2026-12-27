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


def outlined(pix):
    # Check near the midpoint of each side, tolerating inside/outside strokes.
    data, stride, step = pix.get_pixels(), pix.get_rowstride(), pix.get_n_channels()
    def teal(x, y):
        i = y * stride + x * step
        return all(abs(a - b) <= 4 for a, b in zip(data[i:i+3], (13, 179, 143)))
    return [any(teal(x + dx, y + dy) for dx in range(-3, 4) for dy in range(-3, 4))
            for x, y in [(132, 253), (484, 253), (308, 170), (308, 336)]]


def check_drag(code, full, opt_out=False, cancel=False):
    # Start on blank space and drag upwards across the fixture button.
    start, finish = (132, 336), (484, 170)
    move(*start)
    wait(.3)
    before = desktop()
    key(50, 133, code)
    wait(.6)
    hover = desktop()
    assert not any(outlined(hover)) and not wins()
    assert bytes((13, 179, 143)) * 8 not in hover.get_pixels(), 'unexpected hover outline'
    native_drag(start, finish)
    edges = outlined(desktop())
    if cancel:
        key(9)
    mouse(0)
    assert all(edges), (code, edges)
    wait(1.35)
    assert not any(outlined(desktop())) and not badge()
    if cancel:
        assert not wins() and not requests
        return
    assert len(wins()) == 1, wins()
    _, _, left, top = wins()[0]
    assert not requests, 'selection sent a request before submit'
    if opt_out:
        click(left + 238, top + 62)
    click(left + 54, top + 17)
    wait(.85)
    assert len(requests) == 1
    images = [decode(item['image_url']['url']) for item in requests.pop()
              if item['type'] == 'image_url']
    expected = [(352, 166)] + ([(1240, 860)] if full else [])
    sizes = [(p.get_width(), p.get_height()) for p in images]
    assert sizes == expected, (code, opt_out, sizes)
    # Compare the exact pixels, including the starting badge and pointer area.
    reference = before.new_subpixbuf(132, 170, 352, 166)
    assert pixels(images[0]) == pixels(reference), 'dirty or shifted crop'
    if full:
        assert pixels(images[1]) == pixels(before), 'dirty monitor capture'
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
    for enabled in (True, False):
        cfg.write_text(json.dumps({'provider': 'api', 'model': 'Demo', 'context': enabled,
                                   'endpoint': f'http://127.0.0.1:{server.server_port}/v1'}))
        app = launch()
        try:
            wait(1)
            for code in (24, 38):  # Q and A
                check_drag(code, enabled)
                if enabled:
                    check_drag(code, enabled, cancel=True)
            if enabled:
                check_drag(24, False, opt_out=True)
        finally:
            end(app)
finally:
    server.shutdown()
    server.server_close()
    cfg.unlink(missing_ok=True)
print('PASS live and frozen outlines, clean PNGs in order, global and per-request opt-out')
