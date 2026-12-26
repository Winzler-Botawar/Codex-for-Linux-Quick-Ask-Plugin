from smoke import *

def bindings():
 return subprocess.check_output(['gsettings','get','org.gnome.settings-daemon.plugins.media-keys','custom-keybindings'],text=True)
def im():
 return subprocess.check_output(['fcitx5-remote'],text=True).strip()
assert os.environ['HOME']==str(base/'home')
initial=bindings()
w,f=fixture()
p=launch()
try:
 wait(2)
 paths=bindings()
 assert 'quick-ask-pick/' in paths and 'quick-ask-capture/' in paths,paths
 key(9);wait(.5);w.present();wait(.5)
 f.grab_focus();f.select_region(15,17);wait(.6)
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
finally:end(p)
assert bindings()==initial
print('PASS GNOME Shell hotkeys in both orders, Fcitx5 input state, picker and cleanup')
