from smoke import *
import json
cfg=base/'config/quick-ask-desktop/settings.json'
cfg.write_text(json.dumps({'captureKey': 'Shift+Win+A', 'automatic': True}))  # Previous release.
w,f=fixture()
p=launch()
try:
 wait(.6);other('--settings');wait(1.4);click(344,311);wait(.23);snap('keys')
 click(873,278);key(50,133,25);wait(.3);snap('newKeys');click(921,668);wait(.7);snap('saved')
 assert cfg.exists(), 'not saved'
 config=json.loads(cfg.read_text())
 print('check saved, key:',config['askKey'])
 assert config['askKey']=='Shift+Win+W' and not config['token']
 assert 'captureKey' not in config and 'automatic' not in config
 key(9);wait(.45);w.present();f.grab_focus();wait(.3);f.select_region(15,17);wait(.3)
 key(50,133,24);wait(.4);assert not badge() and not wins()
 key(50,133,25);wait(.65);assert badge() and not wins(),wins()
 move(194,193);wait(.4);mouse(1);wait(.1);mouse(0);wait(1.25);snap('selected2')
 assert len(wins())==1 and wins()[0][2]>0,wins()
 key(9);wait(.5)
 other('--settings');wait(1.1);click(790,298);snap('api')
 print('PASS edited shortcut, persisted, triggered')
finally:
 end(p);cfg.unlink(missing_ok=True)
