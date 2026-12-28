"""Shows a series of test statuses on Discord, 12 seconds each, then removes itself. Reads nothing, saves nothing."""
import json, os, socket, struct, time
APP = "1586572416941948950"
now = int(time.time() * 1000)
H = 3600_000
P = "https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/"
CASES = [
    ("01 start 0", dict(type=0, timestamps=dict(start=0))),
    ("02 start 1", dict(type=0, timestamps=dict(start=1))),
    ("03 start future", dict(type=0, timestamps=dict(start=now + H))),
    ("04 listening future", dict(type=2, timestamps=dict(start=now + H))),
    ("05 end past", dict(type=0, timestamps=dict(end=now - H))),
    ("06 start+end past", dict(type=2, timestamps=dict(start=now - 2 * H, end=now - H))),
    ("07 both future", dict(type=2, timestamps=dict(start=now + H, end=now + 2 * H))),
    ("08 listening end 0", dict(type=2, timestamps=dict(start=now, end=0))),
    ("09 streaming", dict(type=1, url="https://www.twitch.tv/discord")),
    ("10 custom", dict(type=4, state="ten")),
    ("11 hang", dict(type=6)),
    ("12 small only", dict(type=0, assets=dict(small_image=P + "fire.jpg", small_text="small"))),
    ("13 text no image", dict(type=2, assets=dict(large_text="third"))),
    ("14 party no state", dict(type=0, party=dict(id="x", size=[2, 5]), state=None)),
    ("15 party listening", dict(type=2, party=dict(id="x", size=[2, 5]))),
    ("16 watching text", dict(type=3, assets=dict(large_image=P + "fire.jpg", large_text="third"))),
    ("17 emoji", dict(type=0, emoji=dict(name="\U0001F525"))),
    ("18 buttons", dict(type=0, buttons=[dict(label="b" * 32, url="https://example.com"), dict(label="two", url="https://example.com")])),
]
def connect():
    for d in (os.environ.get("TMPDIR"), "/tmp"):
        for i in range(10):
            try:
                s = socket.socket(socket.AF_UNIX); s.connect(os.path.join(d or "/tmp", f"discord-ipc-{i}")); return s
            except OSError:
                pass
    raise SystemExit("Discord isn't open.")
def read(n):
    b = b""
    while len(b) < n:
        m = s.recv(n - len(b))
        if not m: raise SystemExit("Discord closed the connection.")
        b += m
    return b
def send(op, v):
    b = json.dumps(v).encode(); s.sendall(struct.pack("<II", op, len(b)) + b)
    op, n = struct.unpack("<II", read(8)); return json.loads(read(n))
s = connect(); s.settimeout(10)
print(send(0, dict(v=1, client_id=APP)).get("evt"))
def show(a): return send(1, dict(cmd="SET_ACTIVITY", nonce=str(time.time()), args=dict(pid=os.getpid(), activity=a)))
for name, a in CASES:
    full = {k: v for k, v in {"details": name, "state": "line two", **a}.items() if v is not None}
    r = show(full); err = r.get("evt") == "ERROR"
    print(name, (r.get("data") or {}).get("message") if err else "ok")
    if err: show(dict(type=0, details=name + " REFUSED", state=str(r["data"].get("message"))[-120:]))
    time.sleep(12)
show(None); print("Done.")
