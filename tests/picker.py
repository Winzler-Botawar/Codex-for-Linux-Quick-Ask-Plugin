from smoke import *
w,f=fixture()
clicked=[]
w.get_child().get_children()[-1].connect("clicked",lambda *_:clicked.append(1))
p=launch()
try:
 wait(1)
 f.select_region(15,17)
 wait(.15)
 key(50,133,24)
 wait(.65)
 move(150,195);wait(.6);snap('selecting')
 assert cursor()[2:]==help_shape and not wins()
 mouse(1);wait(.06);mouse(0);wait(1.35);snap('picked')
 assert cursor()[2:]!=help_shape and not clicked
 ww,hh,left,top=wins()[0]
 assert (ww,hh)==(324,84),(ww,hh)
 click(left+236,top+17);wait(.35);snap('preview')
 assert wins()[0][:2]==(380,320),wins()
 click(left+315,top+235);wait(.35)
 assert wins()[0][:2]==(324,84),wins()
 click(left+100,top+62);paste('多行输入测试，'*30);wait(.35)
 assert 84<wins()[0][1]<=190,wins()
 key(9);wait(.4)
 move(512,200);key(133,50,24);wait(.65);assert cursor()[2:]==help_shape
 move(40,125);mouse(1);wait(.1);move(437,232);wait(.3);snap('picker-drag')
 assert not wins()
 mouse(0);wait(1.35);snap('picked-drag')
 assert wins() and cursor()[2:]!=help_shape
 key(9);wait(.42)
 for cancel in ('esc','right'):
  other('--ask');wait(.55);assert cursor()[2:]==help_shape
  if cancel=='esc':
   key(9)
  else:
   for state in (1,0):xt.XTestFakeButtonEvent(display,3,state,0)
   x.XSync(display,0)
  wait(.3)
  assert cursor()[2:]!=help_shape and not wins()
 key(50,133,38);wait(.7);move(100,120);mouse(1);move(320,240);wait(.2);mouse(0);wait(1.4)
 assert wins() and wins()[0][:2]==(324,84),wins()
 print('PASS question cursor, click, selection preview, multiline, drag, cancellation and frozen capture')
finally:end(p)
