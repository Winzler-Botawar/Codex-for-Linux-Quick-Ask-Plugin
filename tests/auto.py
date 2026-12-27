"""A stale automatic=True setting must not arm the picker or steal focus."""
import json
from smoke import *

cfg = base / 'config/quick-ask-desktop/settings.json'
cfg.write_text(json.dumps({'automatic': True}))
window, field = fixture()
field.select_region(0, 0)
app = launch()


def ordinary_selection():
    field.select_region(0, 0)
    wait(.1)
    native_drag((49, 145), (185, 145))
    mouse(0)
    assert_idle(window)
    bounds = field.get_selection_bounds()
    assert bounds, 'ordinary text selection was swallowed'
    return field.get_text()[bounds[0]:bounds[1]]


try:
    wait(1)
    window.present()
    field.grab_focus()
    move(160, 145)
    assert_idle(window, .4)
    for start, end_pos in [(15, 17), (0, 2), (0, 0)]:
        field.select_region(start, end_pos)
        assert_idle(window)

    selected = ordinary_selection()
    key(37, 54)  # Ctrl+C
    assert_idle(window)
    assert Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text() == selected
    click(90, 145)
    assert not field.get_selection_bounds()
    assert_idle(window, .4)

    for cancel in ('esc', 'right'):
        key(50, 133, 24)
        wait(.55)
        assert badge() and not wins()
        if cancel == 'esc':
            key(9)
        else:
            for state in (1, 0):
                xt.XTestFakeButtonEvent(display, 3, state, 0)
            x.XSync(display, 0)
        wait(.2)
        assert_idle(window, .3)
        ordinary_selection()

    # A successful invocation permits one prompt only.
    ask_for_term(field)
    wait(.45)
    assert len(wins()) == 1 and not window.is_active(), wins()
    key(9)
    wait(.45)
    assert_idle(window, .3)
    ordinary_selection()
    assert app.poll() is None
    print('PASS legacy automatic ignored, ordinary selection and copy, cancel and one-shot Q')
finally:
    end(app)
    cfg.unlink(missing_ok=True)
