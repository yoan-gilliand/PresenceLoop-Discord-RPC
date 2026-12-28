"""Pretends to be Discord's local socket: greets the app and prints everything it sends."""
import itertools, json, os, socket, struct, sys, threading

path = sys.argv[1]
if os.path.exists(path):
    os.unlink(path)
server = socket.socket(socket.AF_UNIX)
server.bind(path)
server.listen()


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


def talk(c, n):
    try:
        while True:
            op, size = struct.unpack("<II", read(c, 8))
            print(f"{n} op{op} {read(c, size).decode()}", flush=True)
            if op == 0:
                send(c, {"cmd": "DISPATCH", "evt": "READY", "data": {"user": {"username": "username", "global_name": "your name"}}, "nonce": None})
            elif op == 1:
                send(c, {"cmd": "SET_ACTIVITY", "evt": None, "data": {}, "nonce": "1"})
    except (EOFError, ConnectionError):
        pass


for n in itertools.count(1):
    threading.Thread(target=talk, args=(server.accept()[0], n), daemon=True).start()
