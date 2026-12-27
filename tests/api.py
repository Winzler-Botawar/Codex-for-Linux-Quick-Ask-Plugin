from smoke import *
import json,threading,http.server
cfg=base/'config/quick-ask-desktop/settings.json'
cfg.parent.mkdir(exist_ok=True,parents=True)
received=[]
class Handler(http.server.BaseHTTPRequestHandler):
 def do_POST(self):
  assert self.path=='/v1/chat/completions'
  d=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
  received.append(d['messages'][0]['content'])
  self.send_response(200)
  self.send_header('Content-Type','text/event-stream')
  self.end_headers()
  for v in ['这里的**极点**指','地球自转轴与地球表面相交的两个点。','\n\n它们分别是北极点和南极点。']:
   self.wfile.write(('data: '+json.dumps({'choices':[{'delta':{'content':v}}]})+'\n\n').encode());self.wfile.flush();time.sleep(.09)
  self.wfile.write(b'data: [DONE]\n\n')
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
cfg.write_text(json.dumps({'provider':'api','model':'Demo','endpoint':'http://127.0.0.1:'+str(server.server_port)+'/v1'}))
w,f=fixture()
p=launch()
try:
 wait(1);selected=ask_for_term(f);snap('ask')
 assert not received
 ww,hh,x,y=wins()[0];click(x+54,y+17);wait(.95);snap('answer')
 assert len(received)==1 and '250' in received[0],received
 assert f'选区：{selected}\n' in received[0] and '地球' in received[0],received
 ww,hh,x,y=wins()[0];click(x+60,y+hh-30);paste('你如何确定？');key(36);wait(1.3);snap('answer2')
 assert len(received)==2 and '250' not in received[-1] and '如何确定' in received[-1] and '北极点' in received[-1],received
 key(9);wait(.4);f.select_region(15,17);wait(.25)
 key(50,133,24);wait(.7);move(194,193);wait(.43);snap('hover')
 assert not wins(),wins()
 mouse(True);wait(.13);mouse(False);wait(1.35);snap('button')
 ww,hh,x,y=wins()[0];click(x+54,y+17);wait(.85);snap('anspic')
 assert len(received)==3 and received[-1][1]['image_url']['url'].startswith('data:image/png;base64,'),str(received[-1])[:190]
 assert len(received[-1])==2, 'a single control click should not attach the monitor'
 assert '显示坐标' in received[-1][0]['text'],str(received[-1][0])[:300]
 key(9);wait(.45)
 f.grab_focus();f.select_region(15,17);wait(.18)
 key(50,133,24);wait(.45)
 native_drag((90,145),(202,145))
 bounds=f.get_selection_bounds()
 assert bounds and bounds!=(15,17) and not wins()
 expected=f.get_text()[bounds[0]:bounds[1]]
 mouse(0);wait(1.3)
 ww,hh,x,y=wins()[0];click(x+54,y+17);wait(.95)
 assert len(received)==4 and isinstance(received[-1],str) and expected in received[-1] and '地球' in received[-1],str(received[-1])[:260]
 print('PASS hotkeys, API streaming, context, followup and PNG')
finally:
 end(p);server.shutdown();cfg.unlink(missing_ok=True)
