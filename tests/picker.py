from smoke import *
w,f=fixture()
clicked=[]
w.get_child().get_children()[-1].connect("clicked",lambda *_:clicked.append(1))
p=launch()
try:
 wait(1)
 f.select_region(15,17)
 move(90,145);wait(.15);ibeam=cursor()[2:]
 move(150,195);wait(.15);arrow=cursor()[2:]
 key(50,133,24)
 wait(.65)
 move(150,195);wait(.6);snap('selecting')
 assert cursor()[2:]==arrow and badge() and not wins()
 mouse(1);wait(.06);mouse(0);wait(1.35);snap('picked')
 assert not badge() and not clicked
 ww,hh,left,top=wins()[0]
 assert (ww,hh)==(324,84),(ww,hh)
 click(left+236,top+17);wait(.35);snap('preview')
 assert wins()[0][:2]==(380,320),wins()
 click(left+315,top+235);wait(.35)
 assert wins()[0][:2]==(324,84),wins()
 click(left+100,top+62);paste('多行输入测试，'*30);wait(.35)
 assert 84<wins()[0][1]<=190,wins()
 key(9);wait(.4)
 move(512,200);key(133,50,24);wait(.65);assert badge()
 move(90,145);wait(.2);assert cursor()[2:]==ibeam
 native_drag((90,145),(202,145));snap('picker-drag')
 bounds=f.get_selection_bounds()
 assert not wins() and bounds and bounds!=(15,17),bounds
 mouse(0);wait(1.35);snap('picked-drag')
 assert len(wins())==1 and not badge()
 ww,hh,left,top=wins()[0]
 click(left+236,top+17);wait(.35)
 assert wins()[0][:2]==(380,210),wins()
 key(9);wait(.42)
 for cancel in ('esc','right'):
  key(50,133,24);wait(.55);assert badge()
  if cancel=='esc':
   key(9)
  else:
   for state in (1,0):xt.XTestFakeButtonEvent(display,3,state,0)
   x.XSync(display,0)
  wait(.3)
  assert not badge() and not wins()
 # The first blank click keeps the one-shot picker armed. A second blank
 # click cancels it and restores the normal pointer state.
 move(490,330);key(50,133,24);wait(.45);click(490,330);wait(.2)
 assert badge() and not wins()
 click(490,330);wait(.85)
 assert not wins() and not badge()
 # Neither the old A shortcut nor CLI flags may start a picker or panel on Openbox.
 normal=cursor()[2:]
 original=f.get_text()
 key(50,133,38);wait(.5)
 assert not badge() and not wins() and cursor()[2:]==normal
 # The unbound keystroke is delivered to the fixture and can replace its selection.
 print('entry length after A:',len(f.get_text()),'original:',len(original))
 w.present();wait(.3);f.grab_focus();wait(.15)
 f.set_text(original);f.select_region(15,17);wait(.25)
 assert f.get_selection_bounds()==(15,17), f.get_selection_bounds()
 for flag in ('--text','--capture','--ask'):
  result=subprocess.run([bin,flag],timeout=4)
  assert result.returncode==0
  assert_idle(w,1.3)
  assert p.poll() is None and f.get_selection_bounds()==(15,17),(flag,p.poll(),f.get_selection_bounds())
 key(50,133,24);wait(.55);assert badge() and not wins()
 native_drag((320,280),(100,120));mouse(0);wait(1.4)
 assert wins() and wins()[0][:2]==(324,84),wins()
 print('PASS native cursor, click, selection preview, multiline, drag, cancellation and disabled CLI')
finally:end(p)
