"""Exercise the compatible model picker with the real WebView and a local API."""
from smoke import *
import http.server
import json
import threading

calls = []


class Catalog(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        calls.append((self.path, self.headers.get('Authorization')))
        if not self.headers.get('Authorization'):
            self.send_error(401)
            return
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        models = ['deepseek-chat', 'alpha-chat', 'alpha-code', 'beta', 'gamma', 'foo/bar']
        self.wfile.write(json.dumps({'data': [{'id': m} for m in models]}).encode())


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Catalog)
threading.Thread(target=server.serve_forever, daemon=True).start()
url = f'http://127.0.0.1:{server.server_port}'
cfg = base / 'config/quick-ask-desktop/settings.json'
cfg.write_text(json.dumps(dict(provider='api', endpoint=url + '/v1/chat/completions',
                               token='dummy', model='old-model')))
p = launch()


def save_and_check(model, token='dummy'):
    click(920, 668)
    wait(.5)
    saved = json.loads(cfg.read_text())
    assert saved['model'] == model
    assert saved['token'] == token


try:
    wait(.7)
    other('--settings')
    wait(1.6)
    assert not calls
    click(930, 600)
    wait(.35)
    paste('alpha')
    key(116)  # Down
    key(36)   # Enter
    save_and_check('alpha-chat')
    click(540, 600)
    wait(.35)
    click(540, 503)
    save_and_check('alpha-code')

    # Changing the URL clears the old key. Manual entry still works on 401.
    click(580, 470)
    key(37, 38)
    paste(url + '/other/')
    click(930, 600)
    wait(.4)
    assert calls == [('/v1/models', 'Bearer dummy')] * 2 + [('/other/models', None)]
    paste('my-custom-model')
    key(9)  # Escape dismisses the list, not the settings window.
    save_and_check('my-custom-model', '')
    print('PASS compatible model picker, authentication and manual fallback')
finally:
    end(p)
    cfg.unlink(missing_ok=True)
    server.shutdown()
