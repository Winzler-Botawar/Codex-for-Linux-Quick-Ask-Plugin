#!/usr/bin/python3
"""X11 selection companion for the official ChatGPT Linux application."""
import json
import os
from pathlib import Path
import signal
import sys
import subprocess
import threading

import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Wnck", "3.0")
try:
    gi.require_version("WebKit2", "4.1")
except ValueError:
    gi.require_version("WebKit2", "4.0")
from gi.repository import Gtk, Gdk, GdkX11, GLib, Wnck, WebKit2

ROOT = Path(__file__).resolve().parent
display = Gdk.Display.get_default()
pointer = display.get_default_seat().get_pointer()
screen = Wnck.Screen.get_default()
screen.force_update()
primary = Gtk.Clipboard.get(Gdk.SELECTION_PRIMARY)
panels = set()


def active_chat():
    win = screen.get_active_window()
    if not win or win.get_class_group().get_id().lower() != "chatgpt":
        return None
    try:
        if os.readlink(f"/proc/{win.get_pid()}/exe") == "/usr/lib/chatgpt/ChatGPT":
            return win.get_xid()
    except OSError:
        pass
    return None


def position(win, x, y, width, height):
    area = display.get_monitor_at_point(x, y).get_workarea()
    width, height = min(width, area.width), min(height, area.height)
    win.set_default_size(width, height)
    win.move(max(area.x, min(x + 12, area.x + area.width - width)),
             max(area.y, min(y + 14, area.y + area.height - height)))


class Panel:
    def __init__(self, selection):
        self.window = Gtk.Window(title="Quick Ask")
        self.window.set_decorated(False)
        self.window.set_keep_above(True)
        self.window.set_skip_taskbar_hint(True)
        visual = self.window.get_screen().get_rgba_visual()
        if visual:
            self.window.set_visual(visual)
        self.window.set_app_paintable(True)
        self.window.connect("destroy", self.close)
        self.window.connect("key-press-event", self.escape)
        self.child = None
        manager = WebKit2.UserContentManager()
        manager.connect("script-message-received::quickAsk", self.message)
        manager.register_script_message_handler("quickAsk")
        self.web = WebKit2.WebView.new_with_user_content_manager(manager)
        self.web.set_background_color(Gdk.RGBA(0, 0, 0, 0))
        self.web.connect("load-changed", self.loaded, selection)
        self.window.add(self.web)
        _, x, y = pointer.get_position()
        position(self.window, x, y, 400, 460)
        panels.add(self)
        self.web.load_uri((ROOT / "panel.html").as_uri())
        self.window.show_all()
        self.window.present()

    def escape(self, win, event):
        if event.keyval == Gdk.KEY_Escape:
            win.destroy()
            return True
        return False

    def loaded(self, web, event, selection):
        if event == WebKit2.LoadEvent.FINISHED:
            lang = GLib.get_language_names()[0].split(".")[0].replace("_", "-")
            self.js("document.documentElement.lang=" + json.dumps(lang) + ";window.openQuickAsk(" + json.dumps(selection[:12000]) + ")")

    def js(self, script):
        if self in panels:
            self.web.evaluate_javascript(script, -1, None, None, None, None, None)
        return False

    def close(self, *_):
        panels.discard(self)
        if self.child and self.child.poll() is None:
            try:
                os.killpg(self.child.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass

    def message(self, manager, result):
        data = json.loads(result.get_js_value().to_string())
        if data.get("close"):
            self.window.destroy()
        elif data.get("drag"):
            _, x, y = pointer.get_position()
            self.window.begin_move_drag(1, x, y, Gdk.CURRENT_TIME)
        elif data.get("selection") and len(panels) < 12:
            Panel(data["selection"])
        elif "request" in data:
            threading.Thread(target=self.explain, args=(int(data["id"]), data["request"]),
                             daemon=True).start()

    def explain(self, ident, request):
        prefix = "window.__codexSelectionExplainerBridge."
        final = {"ok": False, "error": "Quick Ask backend stopped"}
        try:
            with subprocess.Popen(["node", str(ROOT / "server.mjs"), "--desktop"],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True, start_new_session=True) as child:
                self.child = child
                child.stdin.write(json.dumps(request))
                child.stdin.close()
                for line in child.stdout:
                    item = json.loads(line)
                    if "delta" in item:
                        delta = json.dumps(item["delta"])
                        GLib.idle_add(self.js, f"{prefix}append({ident},{delta})")
                    else:
                        final = item
        except (OSError, ValueError) as error:
            final = {"ok": False, "error": str(error)}
        GLib.idle_add(self.js, f"{prefix}resolve({ident},{json.dumps(final)})")


class SelectionAction:
    def __init__(self):
        self.epoch = 0
        self.source = None
        self.watched = None
        self.user_time = Gdk.Atom.intern("_NET_WM_USER_TIME", False)
        self.popup = Gtk.Window(type=Gtk.WindowType.POPUP)
        # Only the rounded button should paint a background, not its X11 host.
        visual = self.popup.get_screen().get_rgba_visual()
        if visual:
            self.popup.set_visual(visual)
        self.popup.set_app_paintable(True)
        self.popup.set_accept_focus(False)
        self.popup.set_keep_above(True)
        label = "这是什么" if GLib.get_language_names()[0].startswith("zh") else "What is this?"
        self.button = Gtk.Button(label=label)
        self.button.connect("clicked", self.click)
        css = Gtk.CssProvider()
        css.load_from_data(b"""
            window, window decoration { background: transparent; box-shadow: none; border: none; }
            button { padding: 5px 12px; font-size: 13px; border-radius: 9px; box-shadow: none; }
        """)
        self.popup.get_style_context().add_provider(css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.button.get_style_context().add_provider(css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.popup.add(self.button)
        primary.connect("owner-change", self.changed)
        screen.connect("active-window-changed", self.focus_changed)
        Gdk.Event.handler_set(self.dispatch)

    def dispatch(self, event):
        # Chromium retains PRIMARY after clearing the highlight. Its own window
        # updates this timestamp on the next press, including very short clicks.
        # Clicking our separate popup does not update the source window.
        try:
            if (self.watched is not None and event.type == Gdk.EventType.PROPERTY_NOTIFY
                    and event.window == self.watched and event.atom == self.user_time):
                self.cancel()
        finally:
            Gtk.main_do_event(event)

    def hide(self):
        self.popup.hide()
        if self.watched is not None:
            if self.added_mask and not self.watched.is_destroyed():
                self.watched.set_events(self.watched.get_events() & ~Gdk.EventMask.PROPERTY_CHANGE_MASK)
            self.watched = None

    def cancel(self):
        # Invalidate a pending show as well as an already visible action.
        self.epoch += 1
        self.hide()
        self.source = None

    def focus_changed(self, *_):
        if self.source != active_chat():
            self.cancel()

    def changed(self, clipboard, event):
        self.cancel()
        self.source = active_chat()
        if self.source and event.owner:
            self.watched = GdkX11.X11Window.foreign_new_for_display(display, self.source)
            if self.watched is None:
                return
            mask = self.watched.get_events()
            self.added_mask = not (mask & Gdk.EventMask.PROPERTY_CHANGE_MASK)
            if self.added_mask:
                self.watched.set_events(mask | Gdk.EventMask.PROPERTY_CHANGE_MASK)
            GLib.timeout_add(100, self.show, self.epoch)

    def show(self, epoch):
        if epoch != self.epoch:
            return False
        if self.source != active_chat():
            self.cancel()
            return False
        _, x, y, mask = Gdk.get_default_root_window().get_device_position(pointer)
        if mask & Gdk.ModifierType.BUTTON1_MASK:
            return True
        position(self.popup, x, y, 108, 34)
        self.popup.show_all()
        GLib.timeout_add_seconds(7, self.dismiss, epoch)
        return False

    def dismiss(self, epoch):
        if epoch == self.epoch:
            self.cancel()
        return False

    def click(self, *_):
        self.hide()
        if self.source and self.source == active_chat():
            primary.request_text(self.selected, self.epoch)

    def selected(self, clipboard, text, epoch):
        if epoch == self.epoch and self.source == active_chat() and text and text.strip() and len(panels) < 12:
            Panel(text.strip())


if __name__ == "__main__":
    if "--check" in sys.argv:
        sys.exit(0)
    action = SelectionAction()
    print("Quick Ask ready for ChatGPT on X11", flush=True)
    Gtk.main()
