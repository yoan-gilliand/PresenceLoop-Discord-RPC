"""One program, three Discord applications: tries which program numbers let them all show. About 4 minutes. Reads nothing, saves nothing."""
import json, os, socket, struct, time
class C:
    def __init__(self, app):
        for d in (os.environ.get("TMPDIR"), "/tmp"):
            for i in range(10):
                try: self.s = socket.socket(socket.AF_UNIX); self.s.connect(os.path.join(d or "/tmp", f"discord-ipc-{i}"))
                except OSError: continue
                self.s.settimeout(10); print(app, self.go(0, dict(v=1, client_id=app)).get("evt"), flush=True); return
        raise SystemExit("Discord isn't open.")
    def read(self, n):
        b = b""
        while len(b) < n:
            m = self.s.recv(n - len(b))
            if not m: raise SystemExit("Discord closed the connection.")
            b += m
        return b
    def go(self, op, v):
        b = json.dumps(v).encode(); self.s.sendall(struct.pack("<II", op, len(b)) + b)
        op, n = struct.unpack("<II", self.read(8)); return json.loads(self.read(n))
    def show(self, a, pid=None):
        r = self.go(1, dict(cmd="SET_ACTIVITY", nonce=str(time.time()), args=dict(pid=pid or os.getpid(), activity=a)))
        print(r["data"].get("message") if r.get("evt") == "ERROR" else "ok", flush=True)
a, b, c = C("1586572416941948950"), C("1587235477000556576"), C("1587236521709281391")
me = os.getpid()
for name, p, q in (("made up", 999_998, 999_999), ("one and two", 1, 2), ("mine plus", me + 1, me + 2), ("same", me, me)):
    print(name, p, q, flush=True)
    a.show(dict(type=0, details="first application", state=name))
    b.show(dict(type=2, details="second application", state=name), p)
    c.show(dict(type=3, details="third application", state=name), q)
    time.sleep(45)
    b.show(None, p); c.show(None, q); time.sleep(5)
a.show(None); print("Done.")
