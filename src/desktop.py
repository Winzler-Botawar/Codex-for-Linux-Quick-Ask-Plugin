#!/usr/bin/python3
"""X11 selection companion for the official ChatGPT Linux application."""
import json
import os
from pathlib import Path
import signal
import sys
import subprocess
import threading

import cairo
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Wnck", "3.0")
try:
    gi.require_version("WebKit2", "4.1")
except ValueError:
    gi.require_version("WebKit2", "4.0")
from gi.repository import Gtk, Gdk, GdkX11, GLib, Wnck, WebKit2

from selection_context import current_rollout, selection_context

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
    def __init__(self, selection, question="", rollout=None, context=None):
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
        self.web.connect("load-changed", self.loaded, selection[:12000], question, rollout, context)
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

    def loaded(self, web, event, selection, question, rollout, context):
        if event != WebKit2.LoadEvent.FINISHED:
            return
        lang = GLib.get_language_names()[0].split(".")[0].replace("_", "-")

        def start():
            # Resolve once per panel, off the GTK thread. Nested panels already
            # have their own source excerpt and must never look up another chat.
            source = context if context is not None else selection_context(rollout, selection)
            args = json.dumps([selection, question, source])
            GLib.idle_add(self.js, f"document.documentElement.lang={json.dumps(lang)};window.openQuickAsk(...{args})")

        threading.Thread(target=start, daemon=True).start()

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
            Panel(data["selection"], data.get("question", ""), context=data.get("context", {}))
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
    BUTTON_WIDTH = 108
    WIDTH = 3 * BUTTON_WIDTH

    def __init__(self):
        self.epoch = 0
        self.source = None
        self.watched = None
        self.user_time = Gdk.Atom.intern("_NET_WM_USER_TIME", False)
        self.selection = None
        self.rollout = None
        # Keep the passive preview unfocused. Only after clicking the text box
        # do we move the controls into a window that accepts keyboard input.
        self.popup = Gtk.Window(type=Gtk.WindowType.POPUP)
        self.popup.set_accept_focus(False)
        self.editor = Gtk.Window(title="Quick Ask")
        self.editor.set_decorated(False)
        self.editor.set_skip_taskbar_hint(True)
        self.editor.set_skip_pager_hint(True)
        self.editor.set_type_hint(Gdk.WindowTypeHint.UTILITY)
        self.editor.connect("key-press-event", self.key_press)
        self.editor.connect("delete-event", self.cancel_editor)
        self.editor.connect("focus-out-event", self.cancel_editor)
        for win in (self.popup, self.editor):
            visual = win.get_screen().get_rgba_visual()
            if visual:
                win.set_visual(visual)
            win.set_app_paintable(True)
            win.set_keep_above(True)
            win.set_resizable(False)
            win.connect("size-allocate", self.layout)

        zh = GLib.get_language_names()[0].startswith("zh")
        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
        self.box.set_size_request(self.WIDTH, -1)
        self.popup.add(self.box)
        self.button = Gtk.Button(label="这是什么？" if zh else "What is this?")
        self.button.set_halign(Gtk.Align.START)
        self.button.set_size_request(self.BUTTON_WIDTH, 34)
        self.button.set_can_focus(False)
        self.button.connect("clicked", self.click)
        self.box.pack_start(self.button, False, False, 0)

        self.bar = Gtk.Box(spacing=6)
        self.bar.set_name("composer")
        self.box.pack_start(self.bar, False, False, 0)
        overlay = Gtk.Overlay()
        self.bar.pack_start(overlay, True, True, 0)
        scroll = Gtk.ScrolledWindow()
        scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.EXTERNAL)
        scroll.set_overlay_scrolling(False)
        scroll.set_propagate_natural_height(True)
        scroll.set_valign(Gtk.Align.CENTER)
        overlay.add(scroll)
        self.input = Gtk.TextView(wrap_mode=Gtk.WrapMode.WORD_CHAR, accepts_tab=False)
        self.input.connect("button-press-event", self.begin_edit)
        self.popup.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
        self.popup.connect("button-press-event", self.begin_edit)
        self.buffer = self.input.get_buffer()
        self.buffer.connect("changed", self.update)
        scroll.add(self.input)
        hint = "针对选中文字提问…" if zh else "Ask about the selection…"
        self.input.get_accessible().set_name(hint)
        self.hint = Gtk.Label(label=hint, xalign=0)
        self.hint.set_no_show_all(True)
        overlay.add_overlay(self.hint)
        overlay.set_overlay_pass_through(self.hint, True)
        self.send = Gtk.Button()
        arrow = Gtk.DrawingArea()
        arrow.set_size_request(16, 16)
        arrow.connect("draw", self.draw_arrow)
        self.send.add(arrow)
        self.send.set_name("send")
        self.send.set_can_focus(False)
        self.send.set_valign(Gtk.Align.END)
        self.send.set_tooltip_text("发送 (Enter)" if zh else "Send (Enter)")
        self.send.get_accessible().set_name("发送" if zh else "Send")
        self.send.connect("clicked", self.submit)
        self.bar.pack_end(self.send, False, False, 0)
        css = Gtk.CssProvider()
        css.load_from_data(b"""
            window, window decoration { background: transparent; box-shadow: none; border: none; }
            button { padding: 4px 9px; font-size: 13px; border-radius: 10px; box-shadow: none;
                     background: @theme_base_color; color: @theme_text_color;
                     border: 1px solid alpha(@theme_text_color,.16); }
            button:hover { background: mix(@theme_base_color,@theme_text_color,.08); }
            #composer { padding: 6px 7px 6px 13px; border-radius: 21px;
                        background: @theme_base_color; border: 1px solid alpha(@theme_text_color,.18); }
            #composer.editing { border-color: alpha(@theme_text_color,.45); }
            textview, textview text, label { background: transparent; color: @theme_text_color;
                                            font-size: 13px; }
            label { color: alpha(@theme_text_color,.58); }
            #send { padding: 0; border: none; min-width: 28px; min-height: 28px;
                    border-radius: 50%; color: @theme_base_color; background: @theme_text_color; }
            #send:disabled { opacity: .28; }
            #send:hover { opacity: .80; }
        """)
        for widget in (self.popup, self.editor, self.button, self.input, self.bar, self.hint, self.send):
            widget.get_style_context().add_provider(css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        line = self.input.create_pango_layout("Ag汉").get_pixel_size()[1]
        scroll.set_min_content_height(line)
        scroll.set_max_content_height(6 * line)
        self.update()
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

    def draw_arrow(self, widget, cr):
        ctx = self.send.get_style_context()
        Gdk.cairo_set_source_rgba(cr, ctx.get_color(ctx.get_state()))
        cr.translate(widget.get_allocated_width() / 2, widget.get_allocated_height() / 2)
        cr.set_line_width(1.8)
        cr.set_line_cap(cairo.LINE_CAP_ROUND)
        cr.set_line_join(cairo.LINE_JOIN_ROUND)
        cr.move_to(0, 6)
        cr.line_to(0, -6)
        cr.move_to(-5, -1)
        cr.line_to(0, -6)
        cr.line_to(5, -1)
        cr.stroke()

    def layout(self, win, allocation):
        if self.box.get_parent() != win or not win.get_realized():
            return
        # The empty area to the right of the action must pass clicks through.
        region = cairo.Region()
        for widget in (self.button, self.bar):
            a = widget.get_allocation()
            region.union(cairo.RectangleInt(a.x, a.y, a.width, a.height))
        win.input_shape_combine_region(region)
        if win == self.editor and self.selection:
            x, y = self.origin
            area = display.get_monitor_at_point(x, y).get_workarea()
            win.move(x, max(area.y, min(y, area.y + area.height - allocation.height)))

    def cancel(self):
        self.epoch += 1
        self.hide()
        self.source = None
        self.rollout = None
        if self.selection is not None:
            self.selection = None
            self.editor.hide()
            self.editor.remove(self.box)
            self.popup.add(self.box)
            self.bar.get_style_context().remove_class("editing")
            self.buffer.set_text("")

    def cancel_editor(self, *_):
        if self.selection:
            self.cancel()
        return True

    def focus_changed(self, *_):
        if not self.selection and self.source != active_chat():
            self.cancel()

    def changed(self, clipboard, event):
        if self.selection:
            return  # Selecting part of a draft also changes PRIMARY.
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
        position(self.popup, x, y, self.WIDTH, 81)
        self.popup.show_all()
        GLib.timeout_add_seconds(7, self.dismiss, epoch)
        return False

    def dismiss(self, epoch):
        if epoch == self.epoch:
            self.cancel()
        return False

    def click(self, *_):
        if self.selection:
            self.open_panel("")
        else:
            self.read_selection(False)

    def begin_edit(self, widget, event):
        if self.selection is not None:
            return False
        if event.y_root < self.popup.get_position()[1] + self.bar.get_allocation().y:
            return False
        if event.button == 1:
            self.read_selection(True)
        return True

    def read_selection(self, edit):
        if self.source and self.source == active_chat():
            primary.request_text(self.selected, (self.epoch, edit))

    def selected(self, clipboard, text, state):
        epoch, edit = state
        if epoch != self.epoch or self.selection or self.source != active_chat():
            return
        if not text or not text.strip() or len(panels) >= 12:
            self.cancel()
            return
        # Freeze the source before the composer takes focus.
        rollout = current_rollout()
        if not edit:
            self.cancel()
            Panel(text.strip(), "", rollout)
            return

        self.epoch += 1  # The preview timeout must never erase a draft.
        self.selection = text.strip()[:12000]
        self.rollout = rollout
        self.origin = self.popup.get_position()
        self.hide()
        self.popup.remove(self.box)
        self.editor.add(self.box)
        self.bar.get_style_context().add_class("editing")
        self.editor.move(*self.origin)
        self.editor.show_all()
        self.input.grab_focus()
        self.editor.present()

    def update(self, *_):
        text = self.buffer.props.text
        self.hint.set_visible(not text)
        self.send.set_sensitive(bool(text.strip()))

    def key_press(self, win, event):
        if event.keyval not in (Gdk.KEY_Escape, Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            return False
        if event.state & Gdk.ModifierType.SHIFT_MASK and event.keyval != Gdk.KEY_Escape:
            return False
        # Let the IME confirm a candidate before treating Enter as send.
        if self.input.im_context_filter_keypress(event):
            return True
        if event.keyval == Gdk.KEY_Escape:
            self.cancel()
        else:
            self.submit()
        return True

    def submit(self, *_):
        question = self.buffer.props.text.strip()
        if question and self.selection:
            self.open_panel(question)

    def open_panel(self, question):
        selection, rollout = self.selection, self.rollout
        self.cancel()
        Panel(selection, question, rollout)


if __name__ == "__main__":
    if "--check" in sys.argv:
        sys.exit(0)
    action = SelectionAction()
    print("Quick Ask ready for ChatGPT on X11", flush=True)
    Gtk.main()
