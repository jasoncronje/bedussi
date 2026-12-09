# Record every rawmem.frz.therm / frz.temp change (ignoring the ts field) for N seconds.
import socket, sys, time
dur = int(sys.argv[1]); out = open(sys.argv[2], "a", buffering=1)
s = socket.create_connection(("127.0.0.1", 4222)); f = s.makefile("rb"); f.readline()
s.sendall(b'CONNECT {"verbose":false}\r\nSUB rawmem.frz.therm 1\r\nSUB rawmem.frz.temp 2\r\nSUB rawmem.frz.health 3\r\nSUB rawmem.log 4\r\n')
last = {}; end = time.time() + dur
while time.time() < end:
    line = f.readline()
    if not line: break
    if line.startswith(b"PING"): s.sendall(b"PONG\r\n"); continue
    if not line.startswith(b"MSG"): continue
    p = line.split(); subj = p[1].decode(); n = int(p[-1]); body = f.read(n+2)[:n]
    key = body.replace(body[body.find(b"bts")+3:body.find(b"bts")+8], b"") if b"bts" in body else body
    if subj in ("rawmem.frz.temp", "rawmem.log") or last.get(subj) != key:
        out.write(f"{time.strftime('%H:%M:%S')} {subj} {body.hex()}\n"); last[subj] = key
