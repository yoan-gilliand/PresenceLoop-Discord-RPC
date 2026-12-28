"""One program, three Discord applications: tries which names let them all show. About 2 minutes. Reads nothing, saves nothing."""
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
A, B, D = "1586572416941948950", "1587235477000556576", "1587236521709281391"
a, b, c, a2 = C(A), C(B), C(D), C(A)
me = os.getpid()
def step(title, *rows):
    print(title, flush=True)
    for con, act, pid in rows: con.show(act, pid)
    time.sleep(35)
    for con, act, pid in rows: con.show(None, pid)
    time.sleep(5)
one = lambda n, t, **k: dict(type=t, details=n, state="application " + n, **k)
Z = "\u200b"; W = "\u2060"
step("1 zero width space at the end", (a, one("first", 0, name="Same"), me), (b, one("second", 2, name="Same" + Z), me), (c, one("third", 3, name="Same" + Z + Z), me))
step("2 word joiner at the end", (a, one("first", 0, name="Same"), me), (b, one("second", 2, name="Same" + W), me), (c, one("third", 3, name="Same" + W + W), me))
step("3 no name, then the same name with a word joiner", (a, one("first", 0), me), (b, one("second", 2, name="PresenceLoop" + W), me), (c, one("third", 3, name="PresenceLoop" + Z), me))
print("Done.")
