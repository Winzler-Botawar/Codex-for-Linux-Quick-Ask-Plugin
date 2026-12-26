# Optional Linux accessibility bridge. All requests come from Rust over private
# pipes. No screen images, API keys or selected strings are passed on argv.
import sys
import signal

def respond(data):
    print(json.dumps(data, ensure_ascii=False), flush=True)

def accessible(pid):
    import gi
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi
    Atspi.init()
    Atspi.set_timeout(140, 300)
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app and app.get_process_id() == pid:
            return app, Atspi

def stack(app, api, x, y):
    coord = api.CoordType.SCREEN
    for i in reversed(range(app.get_child_count())):
        item = app.get_child_at_index(i)
        if not item or not item.get_component_iface() or not item.contains(x, y, coord):
            continue
        for _ in range(24):
            if item.get_role() == api.Role.PASSWORD_TEXT:
                return
            yield item
            child = item.get_accessible_at_point(x, y, coord)
            if not child or child == item or not child.get_component_iface():
                return
            item = child
        return

def main():
    pid, mode = int(sys.argv[1]), sys.argv[2]
    signal.alarm(3)
    if mode == "text":
        req = json.loads(sys.stdin.readline())
        needle = req["text"]
        if os.path.realpath(f"/proc/{pid}/exe") == "/usr/lib/chatgpt/ChatGPT":
            excerpt = selection_context(current_rollout(), needle)
            if excerpt:
                respond("\n".join(v for v in excerpt.values() if v and v != needle))
                return
    if mode == "text":
        if not pid:
            return
        app,api = accessible(pid)
        for item in reversed(list(stack(app,api,req['x'],req['y']))):
            if item.get_text_iface() and item.get_n_selections() > 0:
                s = item.get_selection(0)
                value = item.get_text(s.start_offset,s.end_offset).strip()
                if value == needle:
                    text=item.get_text(max(0,s.start_offset-1100),min(item.get_character_count(),s.end_offset+1100))
                    if text.strip()!=needle:
                        respond(text[:3500])
                    return
        return
    signal.alarm(0)
    target, current = None, None
    for line in sys.stdin:
        try:
            x,y,origin = map(int,line.split())
            if origin != target:
                current = None
                target = origin
                if origin:
                    current = accessible(origin)
            if not current:
                respond(None)
                continue
            app,api = current
            result=None
            for node in stack(app,api,x,y):
                r=node.get_extents(api.CoordType.SCREEN)
                if node.get_role() not in (api.Role.FRAME, api.Role.PANEL, api.Role.FILLER, api.Role.WINDOW) and 6<=r.width<=1160 and 6<=r.height<=720:
                    desc=" · ".join(str(v)[:100] for v in (node.get_localized_role_name(),node.get_name(),node.get_description()) if v)
                    result=[r.x,r.y,r.width,r.height,desc]
            respond(result)
        except Exception:
            respond(None)
try:
    main()
except Exception:
    pass
