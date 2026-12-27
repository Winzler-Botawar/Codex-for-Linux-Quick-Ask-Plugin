import sys,os,subprocess,time,ctypes as c, gi,signal
from pathlib import Path
gi.require_version("Gtk","3.0")
from gi.repository import Gtk, Gdk
assert os.environ["DISPLAY"] not in [":0",":1"]
assert os.environ["XDG_RUNTIME_DIR"] == os.environ["TEST"] + "/run", "Use tests/desktop.sh"
base=Path(os.environ['TEST'])
bin=os.environ['BIN']
x=c.CDLL('libX11.so.6')
x.XOpenDisplay.restype=c.c_void_p
display=c.c_void_p(x.XOpenDisplay(None))
xt=c.CDLL('libXtst.so.6')
def move(a,b):
 xt.XTestFakeMotionEvent(display,-1,a,b,0);x.XSync(display,0)
def mouse(v):
 xt.XTestFakeButtonEvent(display,1,int(v),0);x.XSync(display,0)
def click(a,b):
 move(a,b);mouse(1);mouse(0);wait(.25)
def wait(sec):
 end=time.monotonic()+sec
 while time.monotonic()<end:
  while Gtk.events_pending():Gtk.main_iteration_do(False)
  time.sleep(.003)
def key(*keys):
 for state,sec in ((1,keys),(0,reversed(keys))):
  for code in sec:xt.XTestFakeKeyEvent(display,code,state,0)
  x.XSync(display,0);wait(.05)
def snap(name):
 wait(.15)
 root=Gdk.get_default_root_window()
 pix=Gdk.pixbuf_get_from_window(root,0,0,1240,860)
 pix.savev(str(base/(name+'.png')),'png',[],[])
 print(name,[l.strip()[:115] for l in subprocess.check_output(['xwininfo','-root','-tree'],text=True).splitlines() if 'Quick Ask' in l],flush=True)
def other(cmd):subprocess.run([bin,cmd],check=True,timeout=4)
def wins():
 import re
 lines=subprocess.check_output(['xwininfo','-root','-tree'],text=True)
 return [(int(w),int(h),int(x),int(y)) for w,h,x,y in re.findall(r'"Quick Ask": .*?\s+(\d+)x(\d+).*?\s+\+(\d+)\+(\d+)\s*$',lines,re.M)]
def paste(value):
 cb=Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
 cb.set_text(value,-1);wait(.1);key(37,55);wait(.16)
def fixture():
 w=Gtk.Window(title='Quick Ask test fixture');w.set_default_size(700,335);w.move(24,80)
 box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=14);w.add(box)
 label=Gtk.Label(label='A Quick Ask test window');box.add(label)
 field=Gtk.Entry();field.set_text('地球自转轴穿过的两个点称为地理极点。');box.add(field)
 box.add(Gtk.Button(label='显示坐标'))
 w.show_all();w.present();wait(.5);move(258,145)
 return w,field
def launch():
 return subprocess.Popen([bin,'--tray'],stdout=open(base/'app.log','w'),stderr=subprocess.STDOUT)
def end(p):
 if p.poll() is None:other('--quit');wait(.55)
 if p.poll() is None:p.terminate()
 print('exit',p.wait(timeout=2))

class Cursor(c.Structure):
 _fields_=[('x',c.c_short),('y',c.c_short),('width',c.c_ushort),('height',c.c_ushort),('xhot',c.c_ushort),('yhot',c.c_ushort),('serial',c.c_ulong),('pixels',c.POINTER(c.c_ulong))]
xf=c.CDLL('libXfixes.so.3')
xf.XFixesGetCursorImage.restype=c.POINTER(Cursor)
def cursor():
 ptr=xf.XFixesGetCursorImage(display)
 v=ptr.contents
 res=(v.x,v.y,v.width,v.height,v.xhot,v.yhot)
 x.XFree(ptr)
 print('cursor',res,flush=True)
 return res
def badge():
 lines=subprocess.check_output(['xwininfo','-root','-tree'],text=True).splitlines()
 return any('"Quick Ask · ?"' in line and ' 10x12+' in line for line in lines)
def native_drag(start,end):
 move(*start);wait(.12);mouse(1);wait(.14)
 move((start[0]+end[0])//2,(start[1]+end[1])//2);wait(.1)
 move(*end);wait(.24)

def assert_idle(window, seconds=.8):
 # Check continuously so even a short-lived popup or focus change fails.
 deadline=time.monotonic()+seconds
 while time.monotonic()<deadline:
  wait(.08)
  tree=subprocess.check_output(['xwininfo','-root','-tree'],text=True)
  opened=[line for line in tree.splitlines() if '"Quick Ask":' in line or '"Quick Ask · ' in line]
  assert not opened,opened
  assert window.is_active(), 'Quick Ask took focus'

def ask_for_term(field):
 # Select the end of the fixture sentence, leaving “地球” only in context.
 field.select_region(0,0);wait(.15)
 key(50,133,24);wait(.55)
 assert badge() and not wins()
 native_drag((143,145),(420,145))
 bounds=field.get_selection_bounds()
 mouse(0)
 assert bounds and not wins(),bounds
 selected=field.get_text()[bounds[0]:bounds[1]]
 assert '极点' in selected and '地球' not in selected,selected
 wait(1.35)
 assert len(wins())==1 and not badge(),wins()
 return selected
