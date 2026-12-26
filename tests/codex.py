"""Offline app-server regression using only executables under the test HOME."""
import json
from smoke import *

home = base / 'codex-home'
legacy = home / 'bin'
modern = home / '.nvm/versions/node/v24.16.0/bin'


def fake(directory, body):
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / 'codex'
    path.write_text('#!/usr/bin/python3 -I\n' + body)
    path.chmod(0o700)


fake(legacy, """
import sys
from pathlib import Path
with (Path.home() / 'failed-start').open('a') as log:
    print('attempt', file=log)
print("SyntaxError: Unexpected token '?'", file=sys.stderr)
print("Node.js v12.22.9", file=sys.stderr)
sys.exit(1)
""")
fake(modern, """
import json, os, sys
from pathlib import Path
assert sys.argv[1] == 'app-server'
assert Path(os.environ['PATH'].split(':')[0]) == Path(__file__).parent

def receive(method):
    request = json.loads(input())
    assert request['method'] == method
    return request

def emit(**message):
    print(json.dumps(message), flush=True)

emit(id=receive('initialize')['id'], result={'userAgent': 'offline'})
assert 'id' not in receive('initialized')
thread = receive('thread/start')
assert thread['params']['ephemeral'] and thread['params']['sandbox'] == 'read-only'
emit(id=thread['id'], result={'thread': {'id': 'demo'}})
turn = receive('turn/start')
assert turn['params']['threadId'] == 'demo'
prompt = turn['params']['input'][0]['text']
with (Path.home() / 'prompts').open('a') as f:
    print(json.dumps(prompt), file=f)
emit(id=turn['id'], result={'turn': {'id': 'turn-1'}})
emit(method='item/agentMessage/delta', params={'delta': '模拟回答北极点'})
emit(method='turn/completed', params={'turn': {'status': 'completed'}})
""")


def prompts(count):
    path = home / 'prompts'
    for _ in range(50):
        wait(.08)
        if path.exists() and len(path.read_text().splitlines()) >= count:
            wait(.2)
            return [json.loads(line) for line in path.read_text().splitlines()]
    raise AssertionError(f'missing mock Codex turn {count}')


env = {k: v for k, v in os.environ.items() if k.startswith(('XDG_', 'DBUS_', 'GDK_', 'GSETTINGS_', 'GIO_'))
       or k in ('DISPLAY', 'XAUTHORITY', 'LANG', 'LD_LIBRARY_PATH')}
env.update(HOME=str(home), PATH=str(legacy))
cfg = base / 'config/quick-ask-desktop/settings.json'
cfg.write_text(json.dumps({'provider': 'codex', 'context': False}))
w, field = fixture()
p = subprocess.Popen([bin, '--tray'], env=env)
try:
    wait(1)
    field.select_region(15, 17)
    wait(.25)
    subprocess.run([bin, '--text'], env=env, check=True, timeout=4)
    wait(1.25)
    _, _, left, top = wins()[0]
    click(left + 54, top + 17)
    first, = prompts(1)
    assert (home / 'failed-start').exists()
    assert '极点' in first and '这是什么？' in first
    _, height, left, top = wins()[0]
    click(left + 60, top + height - 30)
    paste('你如何确定？')
    key(36)
    _, second = prompts(2)
    assert '你如何确定？' in second and '模拟回答北极点' in second
    assert (home / 'failed-start').read_text().splitlines() == ['attempt']
    print('PASS Codex startup fallback, initialized handshake, selection and follow-up')
finally:
    end(p)
    cfg.unlink(missing_ok=True)
