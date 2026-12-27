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
import json, os, struct, sys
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
text, *images = turn['params']['input']
sizes = []
paths = []
for item in images:
    assert item['type'] == 'localImage'
    path = Path(item['path'])
    assert path.parent == Path.cwd()
    with path.open('rb') as stream:
        header = stream.read(24)
    assert header[1:4] == b'PNG'
    sizes.append(struct.unpack('>II', header[16:24]))
    paths.append(path)
assert set(paths) == set(Path.cwd().glob('*.png'))
with (Path.home() / 'prompts').open('a') as f:
    print(json.dumps([text['text'], sizes, str(Path.cwd())]), file=f)
emit(id=turn['id'], result={'turn': {'id': 'turn-1'}})
emit(method='item/agentMessage/delta', params={'delta': '模拟回答北极点'})
emit(method='turn/completed', params={'turn': {'status': 'completed'}})
""")


def result(count):
    path = home / 'prompts'
    for _ in range(50):
        wait(.08)
        lines = path.read_text().splitlines() if path.exists() else []
        if len(lines) >= count:
            assert len(lines) == count
            prompt, sizes, temp = json.loads(lines[-1])
            if not Path(temp).exists():
                wait(.2)
                return prompt, sizes
    raise AssertionError(f'missing mock Codex turn {count} or its temporary directory survived')


env = {k: v for k, v in os.environ.items() if k.startswith(('XDG_', 'DBUS_', 'GDK_', 'GSETTINGS_', 'GIO_'))
       or k in ('DISPLAY', 'XAUTHORITY', 'LANG', 'LD_LIBRARY_PATH')}
env.update(HOME=str(home), PATH=str(legacy))
cfg = base / 'config/quick-ask-desktop/settings.json'
cfg.write_text(json.dumps({'provider': 'codex', 'context': True}))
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
    first, sizes = result(1)
    assert not sizes
    assert (home / 'failed-start').exists()
    assert '极点' in first and '这是什么？' in first
    _, height, left, top = wins()[0]
    click(left + 60, top + height - 30)
    paste('你如何确定？')
    key(36)
    second, sizes = result(2)
    assert not sizes
    assert '你如何确定？' in second and '模拟回答北极点' in second
    key(9)
    wait(.5)
    key(50, 133, 24)
    wait(.7)
    assert badge() and not wins()
    native_drag((410, 240), (90, 110))  # Start on blank space, drag up and left.
    mouse(0)
    wait(1.35)
    _, _, left, top = wins()[0]
    click(left + 54, top + 17)
    paired, sizes = result(3)
    assert sizes == [[320, 130], [1240, 860]], sizes
    assert '第一张图' in paired and '第二张图' in paired
    assert '7.26% 至 33.06%' in paired and '12.79% 至 27.91%' in paired
    width, height, left, top = wins()[0]
    click(left + width - 98, top + height - 34)  # Uncheck full-screen context.
    click(left + 60, top + height - 30)
    paste('只看选区')
    key(36)
    crop, sizes = result(4)
    assert sizes == [[320, 130]] and '第二张图' not in crop and '%' not in crop, sizes
    assert (home / 'failed-start').read_text().splitlines() == ['attempt']
    print('PASS Codex fallback, handshake, text history, ordered images, opt-out and cleanup')
finally:
    end(p)
    cfg.unlink(missing_ok=True)
