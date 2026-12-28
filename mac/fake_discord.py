"""Pretends to be Discord's local socket: greets the app and prints everything it sends."""
import json, os, socket, struct, sys

path = sys.argv[1]
if os.path.exists(path):
    os.unlink(path)
server = socket.socket(socket.AF_UNIX)
server.bind(path)
server.listen(1)


def read(c, n):
    b = b""
    while len(b) < n:
        more = c.recv(n - len(b))
        if not more:
            raise EOFError
        b += more
    return b


def send(c, value):
    b = json.dumps(value).encode()
    c.sendall(struct.pack("<II", 1, len(b)) + b)


while True:
    c, _ = server.accept()
    try:
        while True:
            op, n = struct.unpack("<II", read(c, 8))
            print(f"op{op} {read(c, n).decode()}", flush=True)
            if op == 0:
                send(c, {"cmd": "DISPATCH", "evt": "READY", "data": {"user": {"id": "1", "avatar": "x", "username": "username", "avatar_decoration_data": {"asset": "deco"}}}, "nonce": None})
            elif op == 1:
                send(c, {"cmd": "SET_ACTIVITY", "evt": None, "data": {}, "nonce": "1"})
    except (EOFError, ConnectionError):
        pass
