"""End-to-end check of a running Kosh on localhost: every endpoint, live feed, and both tracker protocols. Use a throwaway --state."""
import base64, json, os, socket, struct, sys, time, urllib.error, urllib.request
PORT, GPS = int(sys.argv[1]), int(sys.argv[2])  # third: the --state folder
B = f'http://127.0.0.1:{PORT}'; bad = 0
def ask(path, body=None, head={}, raw=False):
    q = urllib.request.Request(B + path, json.dumps(body).encode() if body is not None else None, {**({'content-type': 'application/json'} if body is not None else {}), **head})
    try:
        with urllib.request.urlopen(q, timeout=8) as r: d = r.read(); return r.status, d if raw else (json.loads(d) if d else None)
    except urllib.error.HTTPError as e: return e.code, e.read()
def ok(name, yes, more=''):
    global bad; bad += not yes; print('ok  ' if yes else 'FAIL', name, more)
class WS:
    def __init__(s):
        s.s = socket.create_connection(('127.0.0.1', PORT), 10); s.s.sendall(f'GET /ws HTTP/1.1\r\nHost: localhost:{PORT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {base64.b64encode(os.urandom(16)).decode()}\r\nSec-WebSocket-Version: 13\r\n\r\n'.encode()); s.f = s.s.makefile('rb')
        while s.f.readline() not in (b'\r\n', b''): pass
    def next(s):
        a, b = s.f.read(2); n = b & 127; n = struct.unpack('>H', s.f.read(2))[0] if n == 126 else struct.unpack('>Q', s.f.read(8))[0] if n == 127 else n; d = s.f.read(n); return d if a & 15 == 2 else json.loads(d) if a & 15 == 1 else None
    def until(s, f, secs=10):
        end = time.time() + secs
        while time.time() < end:
            m = s.next()
            if m is not None and f(m): return m
        raise SystemExit('FAIL nothing came over the live feed')
kind = lambda k: lambda m: isinstance(m, dict) and m['kind'] == k
for p in ['/', '/report', '/driver', '/style.css', '/js/main.js', *[f'/models/{m}.glb' for m in 'truck_large truck_medium truck_mini truck_crane truck_skip bin_steel bin_plastic bin_house bin_underground bin_skip'.split()], '/js/board.js', '/js/studio.js', '/js/command.js', '/landmarks/list.json', '/api/land']: ok('GET ' + p, ask(p, raw=True)[0] == 200)
w = WS(); sites = w.until(kind('sites')); news = w.until(kind('news')); fr = w.until(kind('frame')); ok('live feed', len(sites['sites']) > 7000 and len(fr['trucks']) == 20 and {q['kind'] for q in fr['trucks']} == {'large', 'medium', 'mini', 'crane', 'skip'}, f"{len(sites['sites'])} sites"); fill = w.until(lambda m: isinstance(m, bytes)); ok('levels', len(fill) == 8 + len(sites['sites']))
now = int(time.time()) - 4 * 86400 + 3600; t = now // 604800 * 604800 + 604800 + 8 * 3600; ok('clock jump', ask('/api/clock', {'t': t})[0] == 200); ask('/api/clock', {'speed': 60}); time.sleep(3); w = WS(); f2 = w.until(kind('frame')); ok('clock runs', f2['t'] - t > 90, f"{f2['t'] - t:.0f} s in 3 s"); ask('/api/clock', {'speed': 1}); ok('clock refuses', ask('/api/clock', {'speed': 99999})[0] == 400)
k = next(x for x in f2['trucks'] if x['left'] > 3); c, a = ask(f"/api/ahead/{k['id']}"); ok('ahead', c == 200 and len(a['stops']) > 2 and len(a['line']) > 20, f"{len(a['stops'])} stops, {a['m'] / 1000:.1f} km"); v = [s['in'] for s in a['stops']]; ok('arrival times rise', v == sorted(v) and 0 <= v[0] and v[-1] <= a['secs'] + 1, f'{v[0]:.0f} to {v[-1]:.0f} s'); s0 = a['stops'][0]
c, h = ask('/api/help?x=0&z=0'); ok('help', c == 200 and h == sorted(h, key=lambda q: q[2]) or len(h) > 0, str(h[:2]))
c, r = ask('/api/report', {'kind': 'dump', 'text': '<b>x</b>', 'x': 10, 'z': 10, 'photo': base64.b64encode(b'\xff\xd8\xff\xe0' + b'0' * 100 + b'\xff\xd9').decode()}); ok('report', c == 200, str(r)); rid = r['id']; ok('photo', ask(f'/api/photo/{rid}', raw=True)[0] == 200); ok('report refuses', ask('/api/report', {'kind': 'nonsense', 'x': 1, 'z': 1})[0] == 400 and ask('/api/report', {'kind': 'dump', 'x': 1, 'z': 1, 'photo': base64.b64encode(b'<script>').decode()})[0] == 400)
ok('send to report', ask('/api/send', {'truck': h[0][0], 'report': rid})[0] == 200); ok('report done', ask(f'/api/report/{rid}', {'status': 'done'})[0] == 200)
ok('break', ask(f"/api/truck/{k['id']}", {'broken': True})[0] == 200); x = WS().until(kind('frame')); ok('is broken', next(q for q in x['trucks'] if q['id'] == k['id'])['st'] == 'broken'); ok('repair', ask(f"/api/truck/{k['id']}", {'broken': False})[0] == 200)
d = ask('/api/driver', {'truck': k['id'], 'site': s0['id'], 'act': 'skip'}); ok('driver skips', d[0] == 200, str(d[1])); a2 = ask(f"/api/ahead/{k['id']}")[1]; ok('stop is gone', all(s['id'] != s0['id'] for s in a2['stops']))
c, p = ask('/api/bins', {'add': [0, 0], 'big': 4}); ok('add bins', c == 200 and p['after']['points'] == p['before']['points'] + 1); z = WS().until(kind('sites')); n = len(z['sites']) - 1; ok('resize', ask('/api/bins', {'id': n, 'big': 6})[0] == 200); ok('move', ask('/api/bins', {'id': n, 'to': [150, 50]})[0] == 200); ok('remove', ask('/api/bins', {'id': n, 'remove': True})[0] == 200)
c, p = ask('/api/place', {'limit': 200}); ok('place', c == 200 and p['after']['within'] > .9, str(p['after'])); ok('walk', len(ask('/api/walk?preview=1', raw=True)[1]) > 50000); ok('apply', ask('/api/place', {'apply': True})[0] == 200); ok('reset', ask('/api/place', {'reset': True})[0] == 200)
def kinds(): return [q[12] for q in WS().until(kind('sites'))['sites']]
c, b = ask('/api/board?h=12'); ok('board', c == 200 and len(b['trucks']) == 20 and len(b['hours']) > 20 and all(len(q) == 8 for q in b['hours']), f"{len(b['hours'])} hours")
ok('underground trial', ask('/api/bins', {'trial': ['underground', 5]})[0] == 200 and kinds().count(3) == 5); ok('skip trial', ask('/api/bins', {'trial': ['skip', 3]})[0] == 200 and kinds().count(4) == 3); u = kinds().index(3)
fr = WS().until(kind('frame')); who = {q['id']: q['kind'] for q in fr['trucks']}; c, h2 = ask(f'/api/help?x=0&z=0&site={u}'); ok('only the crane is offered', c == 200 and h2 and {who[q[0]] for q in h2} == {'crane'}, str(h2[:2]))
ok('change kind', ask('/api/bins', {'id': u, 'kind': 'plastic'})[0] == 200 and kinds()[u] == 1); ok('kind refuses', ask('/api/bins', {'id': u, 'kind': 'gold'})[0] >= 400 and ask('/api/bins', {'trial': ['house', 2]})[0] >= 400); ask('/api/place', {'reset': True}); ok('reset kinds', not {3, 4} & set(kinds())); ok('medium trucks', ask('/api/config', {'medium': 7})[0] == 200 and sum(q['kind'] == 'medium' for q in WS().until(kind('frame'))['trucks']) == 7); ask('/api/config', {'medium': 5})
ok('config', ask('/api/config', {'policy': 'smart'})[0] == 200 and ask('/api/config', {'trucks': 0})[0] == 400)
for e in ['bins.csv', 'bins.geojson', f"truck-{k['id']}.gpx"]: c, d = ask('/api/export/' + e, raw=True); ok('export ' + e, c == 200 and len(d) > 300, f'{len(d)} bytes')
# a phone with Traccar Client, then a Teltonika tracker, both driving through the centre
sys.path.insert(0, os.path.dirname(__file__))
ok('phone fix', ask('/gps?id=phone1&lat=42.6629&lon=21.1655&speed=10&bearing=90', raw=True)[0] == 200); nw = WS().until(lambda m: kind('news')(m) and 'phone1' in m['strangers']); ok('phone is offered', True); ok('link', ask('/api/link', {'device': 'phone1', 'name': 'Real 1'})[0] == 200); ask('/gps?id=phone1&lat=42.6630&lon=21.1660&speed=10&bearing=90', raw=True); f = WS().until(lambda m: kind('frame')(m) and any(q['real'] for q in m['trucks'])); q = next(q for q in f['trucks'] if q['real']); ok('real truck on map', q['name'] == 'Real 1' and abs(q['at'][4] - 18.5) < 1, str(q['at']))
def crc(b):
    c = 0
    for x in b:
        c ^= x
        for _ in range(8): c = c >> 1 ^ 0xA001 if c & 1 else c >> 1
    return c
def codec8(lat, lon, kmh): d = bytes([8, 1]) + struct.pack('>QBiiHHBH', int(time.time() * 1000), 0, int(lon * 1e7), int(lat * 1e7), 600, 90, 9, kmh) + bytes([0, 0, 0, 0, 0, 0]) + bytes([1]); return struct.pack('>II', 0, len(d)) + d + struct.pack('>I', crc(d))
s = socket.create_connection(('127.0.0.1', GPS), 5); s.sendall(struct.pack('>H', 15) + b'356307042441013'); ok('tracker accepted', s.recv(1) == b'\x01'); s.sendall(codec8(42.66, 21.16, 22)); ok('packet counted', s.recv(4) == b'\0\0\0\1'); WS().until(lambda m: kind('news')(m) and '356307042441013' in m['strangers']); ok('tracker is offered', True)
ok('unlink', ask('/api/link', {'device': 'phone1', 'drop': True})[0] == 200)
ok('foreign page refused', ask('/api/config', {'trucks': 3}, {'Origin': 'https://example.com'})[0] in (401, 403)); far = {'Host': '192.168.1.5:%d' % PORT}; KEY = open(os.path.join(sys.argv[3], 'key.txt')).read().strip(); ok('elsewhere needs the key', [ask('/api/lan', head=far)[0], ask('/api/config', {'trucks': 9}, far)[0], ask('/api/lan', head={**far, 'x-kosh-key': 'x' * len(KEY)})[0], ask('/api/lan', head={**far, 'x-kosh-key': KEY})[0], ask('/api/world', head=far, raw=True)[0]] == [401, 401, 401, 200, 200]); ok('reports are slowed', [ask('/api/report', {'kind': 'dump', 'x': 1, 'z': 1}, far)[0] for _ in range(10)][-1] == 429); ok('no folder escape', ask('/..%2f..%2fCargo.toml', raw=True)[0] in (400, 404))
c, l = ask('/api/lab', {'cases': [{'name': 'a', 'trucks': 17, 'policy': 'plan', 'always': False}]}); ok('lab starts', c == 200); t0 = time.time()
while time.time() - t0 < 60:
    r = ask(f"/api/lab/{l['id']}")[1]
    if r['done']: break
    time.sleep(.5)
ok('lab done', r['done'], f"{time.time() - t0:.0f} s, {r['cases'][0]['out']['over']:.3f} overflowing"); print('ALL GOOD' if not bad else f'{bad} FAILED'); sys.exit(bad > 0)
