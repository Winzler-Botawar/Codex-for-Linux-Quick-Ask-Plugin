"""Interactive Windows smoke test. Requires pywin32, Pillow and an unlocked desktop.
Use only on a test desktop. The fixture briefly moves the pointer. All model
requests go to an ephemeral loopback server. Do not use a personal config.
"""
import base64
import ctypes
import io
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import queue
import subprocess
import sys
import tempfile
import threading
import time

from PIL import Image
import win32api as api
import win32con as c
import win32gui as gui
import win32process

user32 = ctypes.windll.user32
user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
EXE = Path(sys.argv[1] if len(sys.argv) > 1 else "src-tauri/target/release/quick-ask.exe").resolve(strict=True)
requests = queue.Queue()


class Model(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        assert self.path == "/v1/chat/completions"
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert body["model"] == "test-only" and body["stream"] is True
        requests.put(body["messages"][0]["content"])
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        self.wfile.write(b'data: {"choices":[{"delta":{"content":"QUICK_ASK_OK"}}]}\n\ndata: [DONE]\n\n')


def pause(seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        gui.PumpWaitingMessages()
        time.sleep(.01)


def wait(func, label, seconds=8):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        value = func()
        if value:
            return value
        pause(.04)
    raise AssertionError("Timeout: " + label)


def windows(pid, visible=True):
    result = []
    def collect(hwnd, _):
        if win32process.GetWindowThreadProcessId(hwnd)[1] == pid and (not visible or gui.IsWindowVisible(hwnd)):
            result.append((hwnd, gui.GetClassName(hwnd), gui.GetWindowText(hwnd)))
    gui.EnumWindows(collect, None)
    return result


def mouse_move(pos, parent):
    api.SetCursorPos(pos)
    pause(.10)
    hit = gui.WindowFromPoint(pos)
    assert hit == parent or gui.IsChild(parent, hit), ("Pointer outside the test fixture", gui.GetWindowRect(parent), pos, gui.GetCursorPos())


def click(hwnd, pos, end=None):
    mouse_move(pos, hwnd)
    api.mouse_event(c.MOUSEEVENTF_LEFTDOWN, 0, 0)
    try:
        pause(.08)
        if end:
            for i in range(1, 9):
                api.SetCursorPos(tuple(a+(b-a)*i//8 for a, b in zip(pos, end)))
                pause(.025)
    finally:
        api.mouse_event(c.MOUSEEVENTF_LEFTUP, 0, 0)
    pause(.12)


def available(modifiers):
    if not user32.RegisterHotKey(None, 39, modifiers | 0x4000, ord("Q")):
        return False
    user32.UnregisterHotKey(None, 39)
    return True


def run(tmp, server):
    assert available(3), "Ctrl+Alt+Q must be free on the test desktop"
    folder = tmp / "quick-ask-desktop"
    folder.mkdir()
    config = {"provider": "api", "endpoint": "http://127.0.0.1:%d/v1" % server.server_port,
              "model": "test-only", "context": False, "askKey": "Ctrl+Alt+Q"}
    (folder / "settings.json").write_text(json.dumps(config), encoding="utf-8")
    env = dict(os.environ, LOCALAPPDATA=str(tmp), WEBVIEW2_USER_DATA_FOLDER=str(tmp / "webview"),
               NO_PROXY="*", no_proxy="*")
    proc = subprocess.Popen([EXE, "--tray"], env=env)

    def command(cmd):
        subprocess.run([EXE, cmd], env=env, timeout=5, check=True)

    def window(name):
        return next((h for h, cls, title in windows(proc.pid) if title == name), None)

    def badge():
        return next((h for h, cls, title in windows(proc.pid)
                     if cls == "QuickAskPickerOverlay" and title == "?"), None)

    def arm():
        command("--ask")
        wait(badge, "picker armed")
        pause(.1)

    def close(hwnd):
        gui.PostMessage(hwnd, c.WM_CLOSE, 0, 0)
        wait(lambda: not gui.IsWindow(hwnd), "window closed")
        pause(.2)

    saved = gui.GetCursorPos()
    fixture = None
    try:
        pause(.7)
        assert proc.poll() is None
        assert not window("Quick Ask · 设置") and not available(3), "hotkey registration failed"
        command("--settings")
        settings = wait(lambda: window("Quick Ask · 设置"), "settings WebView2")
        pause(.4)
        command("--settings")
        assert window("Quick Ask · 设置") == settings
        print("Settings and single instance OK", gui.GetWindowRect(settings), flush=True)
        close(settings)
        assert proc.poll() is None
        wc = gui.WNDCLASS()
        wc.hInstance = api.GetModuleHandle(None)
        wc.lpszClassName = "QuickAskSyntheticFixture"
        wc.hCursor = gui.LoadCursor(0, c.IDC_ARROW)
        wc.hbrBackground = gui.GetStockObject(c.WHITE_BRUSH)
        wc.lpfnWndProc = gui.DefWindowProc
        gui.RegisterClass(wc)
        fixture = gui.CreateWindowEx(c.WS_EX_TOPMOST, wc.lpszClassName, "", c.WS_POPUP | c.WS_VISIBLE,
                                     80, 100, 560, 300, 0, 0, 0, None)
        gui.CreateWindow("BUTTON", "Synthetic Button", c.WS_CHILD | c.WS_VISIBLE | c.BS_PUSHBUTTON,
                         30, 125, 176, 44, fixture, 110, 0, None)
        gui.CreateWindow("EDIT", "QuickAskSyntheticText and nearby words", c.WS_VISIBLE | c.WS_CHILD | c.WS_BORDER,
                                30, 205, 460, 36, fixture, 111, 0, None)
        gui.CreateWindow("EDIT", "dummy", c.WS_VISIBLE | c.WS_CHILD | c.WS_BORDER | c.ES_PASSWORD,
                         30, 252, 180, 36, fixture, 112, 0, None)
        gui.ShowWindow(fixture, c.SW_SHOW)
        gui.UpdateWindow(fixture)
        pause(.2)
        mouse_move((190, 160), fixture)
        arm()
        api.mouse_event(c.MOUSEEVENTF_RIGHTDOWN, 0, 0)
        api.mouse_event(c.MOUSEEVENTF_RIGHTUP, 0, 0)
        wait(lambda: not badge(), "right click cancelled")
        assert not window("Quick Ask")
        arm()
        assert gui.GetForegroundWindow() == fixture
        api.keybd_event(c.VK_ESCAPE, 0, 0, 0)
        api.keybd_event(c.VK_ESCAPE, 0, c.KEYEVENTF_KEYUP, 0)
        wait(lambda: not badge(), "Escape cancelled")
        assert not window("Quick Ask")
        print("Right click and Escape OK", flush=True)
        for kind, start, end in [("crop", (130, 130), (350, 190)), ("button", (152, 244), None),
                                 ("text", (112, 314), (176, 314)),
                                 ("forced", (390, 329), (170, 303))]:
            if kind == "crop":
                for ch in [c.VK_CONTROL, c.VK_MENU, ord("Q")]:
                    api.keybd_event(ch, 0, 0, 0)
                for ch in [ord("Q"), c.VK_MENU, c.VK_CONTROL]:
                    api.keybd_event(ch, 0, c.KEYEVENTF_KEYUP, 0)
                wait(badge, "global hotkey")
            else:
                arm()
            if kind == "forced":
                api.keybd_event(c.VK_CONTROL, 0, 0, 0)
            try:
                click(fixture, start, end)
            finally:
                if kind == "forced":
                    api.keybd_event(c.VK_CONTROL, 0, c.KEYEVENTF_KEYUP, 0)
            panel = wait(lambda: window("Quick Ask"), "panel " + kind)
            pause(.45)
            rect = gui.GetWindowRect(panel)
            print(kind, "panel", rect, flush=True)
            assert not badge() and requests.empty(), "data sent before asking"
            dpi = user32.GetDpiForWindow(panel)
            if kind == "crop":
                click(panel, (rect[0] + 235*dpi//96, rect[1] + 16*dpi//96))
                wait(lambda: gui.GetWindowRect(panel)[3] - gui.GetWindowRect(panel)[1] > 200*dpi//96,
                     "selection preview grew")
                pause(.15)
                assert requests.empty(), "data sent when previewing"
                expanded = gui.GetWindowRect(panel)
                click(panel, (expanded[0] + 50*dpi//96, expanded[3] - 80*dpi//96))
                print("Preview without submitting OK", flush=True)
            else:
                click(panel, (rect[0] + 50*dpi//96, rect[1] + 16*dpi//96))
            wait(lambda: not requests.empty(), "local model " + kind)
            content = requests.get()
            pause(.35)
            if kind == "text":
                assert isinstance(content, str) and "QuickA" in content and "nearby words" not in content
                chat = gui.GetWindowRect(panel)
                assert chat[3] - chat[1] > 300*dpi//96
                click(panel, (chat[0] + 70*dpi//96, chat[3] - 35*dpi//96))
                for key in (ord("7"), c.VK_RETURN):
                    assert gui.GetForegroundWindow() == panel
                    api.keybd_event(key, 0, 0, 0)
                    api.keybd_event(key, 0, c.KEYEVENTF_KEYUP, 0)
                    pause(.06)
                wait(lambda: not requests.empty(), "follow-up question")
                followup = requests.get()
                assert "QUICK_ASK_OK" in followup and followup.endswith("7")
                print("SSE response and follow-up OK", flush=True)
            else:
                assert len(content) == 2
                payload = content[1]["image_url"]["url"].split(",", 1)[1]
                png = Image.open(io.BytesIO(base64.b64decode(payload)))
                assert png.size == {"crop": (220, 60), "button": (176, 44), "forced": (220, 26)}[kind], png.size
                if kind == "crop":
                    assert png.getextrema() == ((255, 255),)*3, "overlay leaked into crop"
            print(kind, "loopback request OK", flush=True)
            close(panel)
        arm()
        click(fixture, (112, 362), (145, 362))
        pause(1.2)
        assert not badge() and not window("Quick Ask") and requests.empty()
        print("Password field skipped OK")
        command("--quit")
        proc.wait(timeout=6)
        assert available(3)
        if available(12):
            config.pop("askKey")
            (folder / "settings.json").write_text(json.dumps(config), encoding="utf-8")
            proc = subprocess.Popen([EXE, "--tray"], env=env)
            wait(lambda: not available(12), "Shift+Win+Q registered by default")
            assert proc.poll() is None
            print("Default Shift+Win+Q registered OK")
        else:
            print("Skipped Shift+Win+Q (already in use)")
        print("All Windows smoke checks passed")
    except Exception:
        print("App exit", proc.poll(), "own windows", windows(proc.pid, False), flush=True)
        raise
    finally:
        if fixture:
            gui.DestroyWindow(fixture)
        api.SetCursorPos(saved)
        if proc.poll() is None:
            command("--quit")
            proc.wait(timeout=6)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Model) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            run(Path(tmp), server)
        finally:
            server.shutdown()
