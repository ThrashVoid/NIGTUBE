#!/usr/bin/env python3
"""Stands in for Spotify's Soloist player and Web API, so SkewPlay can be tested without an
account. Runs as the player; the Web API answers on port $SKEWPLAY_STAND_IN_PORT."""
import base64, hashlib, json, os, socket, struct, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

args = dict(zip(sys.argv[1::2], sys.argv[2::2]))
data, name = args["--data-dir"], args["--device-name"]
LENGTH = float(os.environ.get("SKEWPLAY_STAND_IN_LENGTH", "4"))
lock = threading.RLock()
clients = []
log = open(os.environ["SKEWPLAY_STAND_IN_LOG"], "a") if "SKEWPLAY_STAND_IN_LOG" in os.environ else open(os.devnull, "w")

def say(*words): print(*words, file=log, flush=True)
def cover(n): return f"http://127.0.0.1:{os.environ.get('SKEWPLAY_STAND_IN_COVERS', '8124')}/{n % 6:02d}.webp"
def number(uri): return int(hashlib.sha1(uri.encode()).hexdigest(), 16)
def title(uri): return "Song " + uri.split(":")[-1]
def entity(uri):
    return {"uri": uri, "entity_type": "track", "decorations": {"identity": {"name": title(uri)}, "playback": {"duration_ms": int(LENGTH * 1000)},
        "creators": [{"entity": {"uri": "spotify:artist:ar1", "decorations": {"identity": {"name": "The Stand-ins"}}}}],
        "parent": {"entity": {"uri": "spotify:album:al1", "decorations": {"identity": {"name": "Understudies"}}}},
        "visual_identity": {"cover": [{"url": cover(number(uri)), "size": "large"}]}}}

class Player:
    songs, at, queue, status, place, since, repeat, active, volume = [], 0, [], "idle", 0.0, 0.0, False, False, 40
    current = None
    def now(self): return min(LENGTH, self.place + (time.time() - self.since if self.status == "playing" else 0))
    def hold(self): self.place, self.since = self.now(), time.time()
    def position(self): return {"position_ms": int(self.now() * 1000), "timestamp_ms": int(time.time() * 1000), "speed": 1.0 if self.status == "playing" else 0.0}
    def state(self):
        return {"type": "playback_state", "status": self.status, "audio_quality": {"tier": "lossless", "source_bit_depth": 24}, "item": entity(self.current) if self.current else None,
                "position": self.position(), "volume": self.volume, "is_active": self.active}
    def upcoming(self): return {"type": "queue_changed", "previous": [], "upcoming": [{"uid": str(i), "source": "queue", "item": entity(u)} for i, u in enumerate((self.queue + self.songs[self.at + 1:])[:10])]}
    def begin(self, uri, place=0.0):
        self.current, self.place, self.since, self.status, self.active = uri, place, time.time(), "playing", True
        say("plays", uri)
        for e in ({"type": "track_changed", "item": entity(uri)}, {"type": "playback_changed", "status": "playing"}, self.state(), self.upcoming()): shout(e)
    def next(self):
        if self.queue: return self.begin(self.queue.pop(0))
        if self.at + 1 < len(self.songs): self.at += 1; return self.begin(self.songs[self.at])
        self.hold(); self.status = "idle"; say("idle"); shout({"type": "playback_changed", "status": "idle"}); shout(self.state())
player = Player()

def frame(text):
    b = text.encode()
    head = bytes([0x81]) + (bytes([len(b)]) if len(b) < 126 else bytes([126]) + struct.pack(">H", len(b)) if len(b) < 65536 else bytes([127]) + struct.pack(">Q", len(b)))
    return head + b
def shout(event):
    for c in list(clients):
        try: c.sendall(frame(json.dumps(event)))
        except OSError: clients.remove(c)
def exactly(c, n):
    out = b""
    while len(out) < n:
        part = c.recv(n - len(out))
        if not part: raise OSError
        out += part
    return out
def serve(c):
    head = b""
    while b"\r\n\r\n" not in head: head += c.recv(4096)
    key = next(l.split(b":", 1)[1].strip() for l in head.split(b"\r\n") if l.lower().startswith(b"sec-websocket-key"))
    accept = base64.b64encode(hashlib.sha1(key + b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest())
    c.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")
    clients.append(c)
    try:
        while True:
            a, b = exactly(c, 2)
            n = b & 127
            if n == 126: n = struct.unpack(">H", exactly(c, 2))[0]
            mask = exactly(c, 4)
            body = bytes(x ^ mask[i % 4] for i, x in enumerate(exactly(c, n)))
            if a & 15 == 1:
                with lock: command(c, json.loads(body))
    except OSError: pass
def command(c, m):
    what = m["command"]
    if what not in ("get_state", "get_auth_state"): say("told", json.dumps({k: v for k, v in m.items() if k != "type"}))
    if what == "get_auth_state": c.sendall(frame(json.dumps({"type": "auth_state", "logged_in": True, "is_active": player.active, "device_name": name})))
    elif what == "get_state": c.sendall(frame(json.dumps(player.state())))
    elif what == "pause" and player.status == "playing": player.hold(); player.status = "paused"; shout({"type": "playback_changed", "status": "paused"}); shout(player.state())
    elif what == "play" and "uri" in m: player.songs, player.at = [m["uri"]], 0; player.begin(m["uri"])
    elif what == "play" and player.current and player.status != "playing": player.since = time.time(); player.status = "playing"; shout({"type": "playback_changed", "status": "playing"}); shout(player.state())
    elif what == "seek": player.place, player.since = m["position_ms"] / 1000, time.time(); shout({"type": "position_sync", "position": player.position()})
    elif what == "skip_next": player.next()
    elif what == "add_to_queue": player.queue.append(m["uri"]); shout(player.upcoming())
    elif what == "set_repeat_track": player.repeat = m["enabled"]
    elif what == "set_volume": player.volume = m["volume"]; shout({"type": "volume_changed", "volume": m["volume"]})
def clock():
    while True:
        time.sleep(0.02)
        with lock:
            if player.status == "playing" and player.now() >= LENGTH: player.begin(player.current) if player.repeat else player.next()

def song(i, album="Understudies"):
    uri = f"spotify:track:t{i}"
    names = ["Blinding Lights", "Levitating", "Midnight City", "Starlight", "Electric Feel", "Sweet Disposition", "Instant Crush", "Tongue Tied", "Kids", "Ribs"]
    artists = ["The Weeknd", "Dua Lipa", "M83", "Muse", "MGMT", "The Temper Trap", "Daft Punk", "GROUPLOVE", "MGMT", "Lorde"]
    return {"uri": uri, "id": f"t{i}", "type": "track", "explicit": i % 5 == 2, "name": names[i % 10], "duration_ms": 180000 + 7000 * (i % 10), "artists": [{"name": artists[i % 10], "uri": "spotify:artist:ar1"}],
            "album": {"uri": "spotify:album:al1", "name": album, "images": [{"url": cover(i), "width": 300}]}}
def card(kind, i):
    words = {"playlist": ["Late Night Drive", "Focus Flow", "Gym Mix", "Rainy Day", "Road Trip"], "album": ["Discovery", "Currents", "Melodrama", "Absolution", "Oracular Spectacular"], "artist": ["Daft Punk", "Lorde", "Muse", "M83", "MGMT"]}[kind]
    return {"uri": f"spotify:{kind}:{kind[:2]}{i}", "id": f"{kind[:2]}{i}", "name": words[i % 5], "images": [{"url": cover(i + 2), "width": 300}], "owner": {"display_name": "Stand-in", "id": "me"}, "artists": [{"name": "The Stand-ins"}], "release_date": "2013-05-17"}
class Web(BaseHTTPRequestHandler):
    def log_message(self, *_): pass
    def answer(self, value, status=200):
        body = b"" if value is None else json.dumps(value).encode()
        self.send_response(status); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        path, _, query = self.path.partition("?")
        base = f"http://127.0.0.1:{self.server.server_port}"
        if self.headers.get("Authorization") != "Bearer good": return self.answer({"error": {"status": 401, "message": "expired"}}, 401)
        page = lambda items: self.answer({"items": items, "next": None})
        if path == "/me": return self.answer({"id": "me", "display_name": "Stand-in"})
        if path == "/me/player/devices": return self.answer({"devices": [{"id": "dev1", "name": name}]})
        if path == "/me/player/recently-played": return page([{"track": song(i)} for i in range(10)])
        if path == "/me/top/tracks": return page([song(i) for i in range(4, 14)])
        if path == "/me/top/artists": return page([card("artist", i) for i in range(5)])
        if path == "/me/tracks":
            if "offset=50" in query: return page([{"track": song(i)} for i in range(50, 63)])
            return self.answer({"items": [{"track": song(i)} for i in range(50)], "next": base + "/me/tracks?offset=50&limit=50"})
        if path == "/me/playlists": return page([card("playlist", i) for i in range(5)])
        if path == "/me/albums": return page([{"album": card("album", i)} for i in range(5)])
        if path == "/me/following": return self.answer({"artists": {"items": [card("artist", i) for i in range(5)], "next": None}})
        if path == "/me/library/contains": return self.answer([False])
        if path == "/search": return self.answer({"tracks": {"items": [song(i) for i in range(10)], "next": None}} if "type=track" in query else {"playlists": {"items": [None, card("playlist", 1)], "next": None}})
        if path == "/playlists/pl1/items": return self.answer({"error": {"status": 403, "message": "Forbidden"}}, 403)
        if path.endswith("/items") and "limit=1" in query.split("&"): return self.answer({"items": [], "next": None, "total": 12})
        if path.endswith("/items"): return page([{"item": song(i)} for i in range(12)])
        if path.startswith("/playlists/"): return self.answer({**card("playlist", 0), "items": {"total": 12}})
        if path.startswith("/albums/"): return self.answer({**card("album", 0), "tracks": {"items": [{k: v for k, v in song(i).items() if k != "album"} for i in range(9)], "next": None}})
        if path.endswith("/top-tracks"): return self.answer({"error": {"status": 403, "message": "Forbidden"}}, 403)
        if path.endswith("/albums"): return page([card("album", i) for i in range(5)])
        if path.startswith("/artists/"): return self.answer(card("artist", 0))
        if path.startswith("/tracks/"): return self.answer(song(1))
        self.answer({"error": {"status": 404, "message": "nothing"}}, 404)
    def body(self): return self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
    def do_POST(self):
        form = self.body()
        say("asked", self.path)
        if self.path == "/api/token": return self.answer({"access_token": "good", "expires_in": 3600, **({"refresh_token": "kept"} if "authorization_code" in form else {})})
        self.answer({"uri": "spotify:playlist:new"}, 201)
    def do_PUT(self):
        body = self.body()
        say("asked", self.path.partition("?")[0], len(json.loads(body or "{}").get("uris", [])))
        if self.path.startswith("/me/player/play"):
            m = json.loads(body)
            with lock: player.songs, player.at, player.queue = m["uris"], 0, []; player.begin(m["uris"][0], m.get("position_ms", 0) / 1000)
        self.answer(None, 204)
    do_DELETE = do_PUT

if "SKEWPLAY_STAND_IN_PORT" in os.environ:
    ThreadingHTTPServer.allow_reuse_address = True
    threading.Thread(target=ThreadingHTTPServer(("127.0.0.1", int(os.environ["SKEWPLAY_STAND_IN_PORT"])), Web).serve_forever, daemon=True).start()
threading.Thread(target=clock, daemon=True).start()
listener = socket.create_server(("127.0.0.1", 0))
for file, words in (("ws.addr", "127.0.0.1"), ("ws.port", str(listener.getsockname()[1]))):
    with open(os.path.join(data, file), "w") as f: f.write(words)
say("started", name, "volume", args["--initial-volume"])
# It ends with SkewPlay, as the real one does through Windows.
parent = os.getppid()
threading.Thread(target=lambda: [time.sleep(0.5) for _ in iter(lambda: os.getppid() == parent, False)] and os._exit(0), daemon=True).start()
while True: threading.Thread(target=serve, args=(listener.accept()[0],), daemon=True).start()
