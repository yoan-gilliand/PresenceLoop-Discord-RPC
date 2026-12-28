"""Shows one test status from the PresenceLoop application, 30 seconds per type, twice. Reads nothing, saves nothing."""
import json, os, socket, struct, time
s = None
for d in (os.environ.get("TMPDIR"), "/tmp"):
    for i in range(10):
        try:
            if not s:
                t = socket.socket(socket.AF_UNIX); t.connect(os.path.join(d or "/tmp", f"discord-ipc-{i}")); s = t
        except OSError: pass
if not s: raise SystemExit("Discord isn't open.")
s.settimeout(10)
def read(n):
    b = b""
    while len(b) < n:
        m = s.recv(n - len(b))
        if not m: raise SystemExit("Discord closed the connection.")
        b += m
    return b
def go(op, v):
    b = json.dumps(v).encode(); s.sendall(struct.pack("<II", op, len(b)) + b)
    op, n = struct.unpack("<II", read(8)); return json.loads(read(n))
go(0, dict(v=1, client_id="1586572416941948950"))
def show(a): return go(1, dict(cmd="SET_ACTIVITY", nonce=str(time.time()), args=dict(pid=os.getpid(), activity=a))).get("evt") or "ok"
for turn in range(2):
    for k, name in ((0, "playing"), (2, "listening"), (3, "watching"), (5, "competing")):
        print(name, show(dict(type=k, details="script " + name, state="other app")), flush=True); time.sleep(30)
show(None); print("Done.")
