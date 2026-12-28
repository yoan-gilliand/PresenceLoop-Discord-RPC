"""Shows two test statuses at once on Discord. Reads nothing, saves nothing."""
import json, os, socket, struct, time
APP = "1586572416941948950"
P = "https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/"
class C:
    def __init__(self, pid):
        self.pid = pid
        for d in (os.environ.get("TMPDIR"), "/tmp"):
            for i in range(10):
                try:
                    self.s = socket.socket(socket.AF_UNIX); self.s.connect(os.path.join(d or "/tmp", f"discord-ipc-{i}")); self.s.settimeout(10); self.go(0, dict(v=1, client_id=APP)); return
                except OSError: pass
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
        r = self.go(1, dict(cmd="SET_ACTIVITY", nonce=str(time.time()), args=dict(pid=self.pid, activity=a)))
        return r["data"].get("message") if r.get("evt") == "ERROR" else "ok"
a, b = C(os.getpid()), C(os.getppid())
def both(x, y, name):
    print(name, a.show(x), b.show(y), flush=True); time.sleep(25)
one, two = dict(type=0, details="A first", state="one"), dict(type=2, details="B second", state="two")
for turn in range(2):
  a.show(None); b.show(None)
  both(one, two, "1 same app, two programs")
  b.show(None); keep, b.pid = b.pid, a.pid
  both(one, two, "2 same app, same program")
  both(one, dict(two, type=0), "3 same type")
  b.show(None); b.pid = keep
b.show(None)
c = C(a.pid)
b.show(two); c.show(dict(type=3, details="C third", state="three")); print("4 three at once", a.show(one), flush=True); time.sleep(25)
c.show(None); b.show(None); a.show(None); print("Done.")
