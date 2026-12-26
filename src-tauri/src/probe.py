# Optional Linux accessibility bridge. All requests come from Rust over private
# pipes. No screen images, API keys or selected strings are passed on argv.
import json
import os
import signal
import sys
import time


def respond(data):
    print(json.dumps(data, ensure_ascii=False), flush=True)


def accessible(pid):
    import gi
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi
    Atspi.init()
    Atspi.set_timeout(100, 250)
    desktop = Atspi.get_desktop(0)
    deadline = time.monotonic() + 0.15
    for i in range(min(128, desktop.get_child_count())):
        if time.monotonic() >= deadline:
            return
        app = desktop.get_child_at_index(i)
        if app and app.get_process_id() == pid:
            return app, Atspi


def stack(app, api, x, y):
    """Follow the component at the point, including embedded web processes."""
    coord = api.CoordType.SCREEN
    deadline = time.monotonic() + 0.14
    seen = set()

    def bounds(node):
        if not node or node in seen or 'Component' not in node.get_interfaces():
            return None
        r = node.get_extents(coord)
        if r.x <= x < r.x + r.width and r.y <= y < r.y + r.height:
            return r

    count = app.get_child_count()
    for i in reversed(range(max(0, count - 32), count)):
        if time.monotonic() >= deadline:
            return
        node = app.get_child_at_index(i)
        rect = bounds(node)
        if not rect or node.get_state_set().contains(api.StateType.ICONIFIED):
            continue
        budget = 32
        while rect and len(seen) < 32:
            seen.add(node)
            yield node, rect
            if node.get_role() == api.Role.PASSWORD_TEXT or time.monotonic() >= deadline:
                return
            try:
                child = node.get_accessible_at_point(x, y, coord)
                rect = bounds(child)
            except Exception:
                rect = None
            # GTK's accessibility socket can return itself or an error at the
            # process boundary. Only descend into children covering this point.
            if not rect and budget:
                count = node.get_child_count()
                for index in reversed(range(max(0, count - budget), count)):
                    if time.monotonic() >= deadline:
                        return
                    budget -= 1
                    child = node.get_child_at_index(index)
                    rect = bounds(child)
                    if rect:
                        break
            if not rect:
                return
            node = child
        return


CONTROLS = {
    "push-button", "button", "toggle-button", "radio-button", "radio", "switch",
    "check-box", "checkbox", "menu-item", "menuitem", "radio-menu-item",
    "check-menu-item", "page-tab", "tab", "slider", "link", "combo-box",
    "combobox", "tree-item", "option", "scroll-bar", "spin-button",
}
TEXT = {"entry", "text", "textbox", "terminal", "editbar", "searchbox"}
WEB_TEXT = {"static", "paragraph", "heading", "caption", "generic", "label"}
VISUAL = {"image", "img", "icon", "progress-bar", "math", "table-cell", "list-item"}
EMPTY = {"hit": None, "selectable": False, "protected": False}


def inspect_point(app, api, x, y):
    control = target = None
    web = selectable = False
    for node, rect in stack(app, api, x, y):
        role = node.get_role().value_nick
        if role == "password-text":
            return {**EMPTY, "protected": True}
        if role.startswith("document-"):
            web = True
            continue
        # WebKit may expose generic AT-SPI roles for links and textboxes.
        attrs = node.get_attributes() or {}
        if attrs.get("text-input-type") == "password":
            return {**EMPTY, "protected": True}
        web |= "tag" in attrs
        role = attrs.get("computed-role") or role
        if role in CONTROLS:
            control = (node, rect)
            continue
        if role not in TEXT | WEB_TEXT | VISUAL:
            continue
        if 'Text' in node.get_interfaces():
            state = node.get_state_set()
            selectable |= (role in TEXT or state.contains(api.StateType.SELECTABLE_TEXT)
                           or state.contains(api.StateType.EDITABLE)
                           or (role == "label" and state.contains(api.StateType.FOCUSABLE))
                           or (web and role in WEB_TEXT and node.get_character_count() > 0))
        if role != "generic":
            target = (node, rect)
    # A label or icon inside a button belongs to the control. A Text
    # interface alone is not evidence of native text selection (e.g. GtkLabel).
    result = {**EMPTY, "selectable": selectable and control is None}
    if control or target:
        node, r = control or target
        if 3 <= r.width <= 4096 and 3 <= r.height <= 1080 and r.width * r.height <= 1160 * 720:
            fields = (node.get_localized_role_name(), node.get_name(), node.get_description())
            desc = " · ".join(str(v)[:100] for v in fields if v)
            result["hit"] = [r.x, r.y, r.width, r.height, desc]
    return result


def selected_text(pid):
    req = json.loads(sys.stdin.readline())
    needle = req["text"]
    if os.path.realpath(f"/proc/{pid}/exe") == "/usr/lib/chatgpt/ChatGPT":
        excerpt = selection_context(current_rollout(), needle)
        if excerpt:
            respond("\n".join(v for v in excerpt.values() if v and v != needle))
            return
    current = accessible(pid) if pid else None
    if not current:
        return
    app, api = current
    for item, _ in reversed(list(stack(app, api, req["x"], req["y"]))):
        if item.get_role() == api.Role.PASSWORD_TEXT:
            return
        if 'Text' in item.get_interfaces() and item.get_n_selections() > 0:
            s = item.get_selection(0)
            value = item.get_text(s.start_offset, s.end_offset).strip()
            if value == needle:
                text = item.get_text(max(0, s.start_offset - 1100),
                                     min(item.get_character_count(), s.end_offset + 1100))
                if text.strip() != needle:
                    respond(text[:3500])
                return


def main():
    pid, mode = int(sys.argv[1]), sys.argv[2]
    if mode == "text":
        signal.alarm(3)
        selected_text(pid)
        return
    if mode == "pick":
        signal.alarm(2)
    target, current = None, None
    for line in sys.stdin:
        result = EMPTY
        try:
            x, y, origin = map(int, line.split())
            if origin != target or not current:
                current = accessible(origin) if origin else None
                target = origin
            if current:
                result = inspect_point(*current, x, y)
        except Exception:
            current = None
        respond(result if mode == "pick" else result["hit"])


try:
    main()
except Exception:
    pass
