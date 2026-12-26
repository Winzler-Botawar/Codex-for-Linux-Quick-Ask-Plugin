from smoke import *
import json
cfg=base/'config/quick-ask-desktop/settings.json'
cfg.write_text(json.dumps({'automatic':True}))
w,f=fixture()
f.select_region(0,0)
p=launch()
try:
 wait(1)
 other('--settings');wait(1.35);click(789,287);snap('apiCompact');key(9);wait(.48)
 w.present();f.grab_focus();wait(.2);move(160,145)
 f.select_region(15,17);wait(1.35);snap('auto1')
 print('info fixture active',w.is_active())
 assert wins() and w.is_active()
 f.select_region(0,0);wait(.5);snap('autoDismiss')
 assert not wins()
 key(50,133,24);wait(.45);native_drag((49,145),(185,145))
 assert not wins()
 mouse(0);wait(1.6)
 assert len(wins())==1 and not w.is_active(),wins()
 print('PASS automatic prompt and deselection')
finally:
 end(p);cfg.unlink(missing_ok=True)
