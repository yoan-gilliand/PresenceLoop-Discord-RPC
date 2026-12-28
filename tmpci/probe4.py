"""One program, two Discord applications: shows two test statuses for 3 minutes. Reads nothing, saves nothing."""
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
    def show(self, a):
        r = self.go(1, dict(cmd="SET_ACTIVITY", nonce=str(time.time()), args=dict(pid=os.getpid(), activity=a)))
        print(r["data"].get("message") if r.get("evt") == "ERROR" else "ok", flush=True)
a, b = C("1586572416941948950"), C("1587235477000556576")
b.show(dict(type=2, details="pinned", state="second application"))
for i in range(6):
    a.show(dict(type=3 if i % 2 else 0, details=f"turn {i + 1}", state="first application")); time.sleep(30)
a.show(None); b.show(None); print("Done.")
