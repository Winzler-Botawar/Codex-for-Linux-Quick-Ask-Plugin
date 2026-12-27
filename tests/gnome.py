from smoke import *
import shlex
from gi.repository import Gio

schema='org.gnome.settings-daemon.plugins.media-keys'
prefix='/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/'
def bindings():
 return list(Gio.Settings.new(schema).get_strv('custom-keybindings'))
def shortcut(path):
 return Gio.Settings.new_with_path(schema+'.custom-keybinding',path)
def im():
 return subprocess.check_output(['fcitx5-remote'],text=True).strip()
assert os.environ['HOME']==str(base/'home')
assert os.environ['XDG_CONFIG_HOME']==str(base/'config')
initial=bindings()
# Simulate an interrupted upgrade inside desktop.sh's private dconf session.
old=prefix+'quick-ask-capture/'
shortcut(old).set_string('command',shlex.quote(str(Path(bin).resolve()))+' --capture')
shortcut(old).set_string('binding','<Shift><Super>a')
Gio.Settings.new(schema).set_strv('custom-keybindings',initial+[old])
Gio.Settings.sync()
assert old in bindings()
(base / 'config/quick-ask-desktop/settings.json').write_text('{"automatic":true}')
w,f=fixture()
p=launch()
try:
 wait(2)
 paths=bindings()
 pick=prefix+'quick-ask-pick/'
 assert paths==initial+[pick],paths
 assert shortcut(pick).get_string('binding')=='<Shift><Super>q'
 assert not shortcut(old).get_string('binding')
 key(9);wait(.5);w.present();wait(.5)
 f.grab_focus();f.select_region(15,17);assert_idle(w)
 native_drag((52,167),(182,167));mouse(0)
 assert_idle(w)
 assert f.get_selection_bounds()
 f.select_region(15,17);wait(.25)
 move(194,217);wait(.2);arrow=cursor()[2:]
 for seq in [(50,133,24),(133,50,24)]:
  subprocess.run(['fcitx5-remote','-o'],check=True);wait(.3)
  assert im()=='2'
  for v in seq:
   xt.XTestFakeKeyEvent(display,v,1,0);x.XSync(display,0);wait(.085)
  for v in reversed(seq):
   xt.XTestFakeKeyEvent(display,v,0,0);x.XSync(display,0);wait(.055)
  wait(1);move(194,217);wait(.55)
  assert badge() and cursor()[2:]==arrow and not wins()
  mouse(1);wait(.12);mouse(0);wait(1.6)
  assert wins() and wins()[0][:2]==(324,84),wins()
  key(9);wait(.6)
  assert not wins(),wins()
  assert im()=='2'
 key(50,133,24);wait(.65)
 native_drag((52,167),(182,167))
 assert f.get_selection_bounds() and not wins()
 mouse(0);wait(1.3)
 assert len(wins())==1 and not badge()
 ww,hh,left,top=wins()[0]
 click(left+230,top+17);wait(.3)
 assert wins()[0][:2]==(380,210),wins()
 key(9);wait(.6);w.present();wait(.25)
 f.select_region(0,2);assert_idle(w)
finally:end(p)
assert bindings()==initial
print('PASS GNOME one-shot hotkeys, idle selections, Fcitx5 input state, picker and cleanup')
