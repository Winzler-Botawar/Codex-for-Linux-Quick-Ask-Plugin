"""Run on the isolated desktop used by tests/desktop.sh."""
import json
from smoke import Gtk, Path, fixture, os, subprocess, time, wait

src = Path("src-tauri/src")
bridge = (src / "selection_context.py").read_text() + "\n" + (src / "probe.py").read_text()


def query(mode, request):
    proc = subprocess.Popen(
        ["/usr/bin/python3", "-I", "-B", "-c", bridge, str(os.getpid()), mode],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    )
    try:
        proc.stdin.write(request)
        proc.stdin.close()
        deadline = time.monotonic() + 4
        # Process AT-SPI requests while the helper queries this GTK fixture.
        while proc.poll() is None and time.monotonic() < deadline:
            wait(.01)
        assert proc.poll() == 0
        return [json.loads(line) for line in proc.stdout]
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()


window, entry = fixture()
box = window.get_child()
label, _, button = box.get_children()
selectable = Gtk.Label(label="Selectable label")
selectable.set_selectable(True)
box.add(selectable)
password = Gtk.Entry()
password.set_visibility(False)
password.set_text("hidden")
box.add(password)
window.show_all()
wait(.4)
entry.select_region(15, 17)
wait(.1)


def center(widget):
    _, x, y = window.get_window().get_origin()
    frame = widget.get_allocation()
    return x + frame.x + frame.width // 2, y + frame.y + frame.height // 2


def point(widget, pid=os.getpid()):
    x, y = center(widget)
    return f"{x} {y} {pid}\n"


items = (label, entry, button, selectable, password)
request = "".join(map(point, items)) + point(button, 0)
plain, field, action, text, secret, unknown = query("pick", request)
assert not plain["selectable"] and field["selectable"] and text["selectable"]
assert not action["selectable"] and "显示坐标" in action["hit"][4]
assert action["hit"][2:4] == [button.get_allocated_width(), button.get_allocated_height()]
assert secret == {"hit": None, "selectable": False, "protected": True}
assert unknown == {"hit": None, "selectable": False, "protected": False}
assert query("hover", point(button) + point(password)) == [action["hit"], None]
x, y = center(entry)
assert "地球" in query("text", json.dumps({"text": "极点", "x": x, "y": y}))[0]
print("PASS AT-SPI native controls, selectable text, password exclusion and context")
