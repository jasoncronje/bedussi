# Hub side of the night recorder: print every rawmem.> message on the hub's
# NATS to stdout as "HH:MM:SS subject hex" (same format as natsrec.py, decode
# with cbordec.py). Writes nothing on the hub. nightsink.py on the Mac runs it
# over SSH and stores the stream.
import socket, sys, time

s = socket.create_connection(("127.0.0.1", 4222))
f = s.makefile("rb")
f.readline()
s.sendall(b'CONNECT {"verbose":false,"name":"bedussi-nightrec"}\r\nSUB rawmem.> 1\r\n')
out = sys.stdout
while True:
    line = f.readline()
    if not line:
        break
    if line.startswith(b"PING"):
        s.sendall(b"PONG\r\n")
        continue
    if not line.startswith(b"MSG"):
        continue
    p = line.split()
    body = f.read(int(p[-1]) + 2)[:-2]
    out.write(f"{time.strftime('%H:%M:%S', time.gmtime())} {p[1].decode()} {body.hex()}\n")
    out.flush()
