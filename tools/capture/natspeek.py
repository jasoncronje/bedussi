import socket, sys, time, collections
subs = sys.argv[1:] or ["device.>", "rawmem.>", "metrics"]
s = socket.create_connection(("127.0.0.1", 4222))
f = s.makefile("rb")
f.readline()  # INFO
s.sendall(b'CONNECT {"verbose":false}\r\n')
for i, sub in enumerate(subs):
    s.sendall(f"SUB {sub} {i+1}\r\n".encode())
s.sendall(b"PING\r\n")
seen = collections.Counter()
end = time.time() + 25
s.settimeout(2)
while time.time() < end:
    try:
        line = f.readline()
    except socket.timeout:
        continue
    if not line: break
    if line.startswith(b"PING"): s.sendall(b"PONG\r\n"); continue
    if line.startswith(b"HMSG"):
        p = line.split(); subj=p[1].decode(); hl=int(p[-2]); tl=int(p[-1])
        data = f.read(tl+2)[:tl]; hdr=data[:hl]; body=data[hl:]
    elif line.startswith(b"MSG"):
        p = line.split(); subj=p[1].decode(); n=int(p[-1])
        body = f.read(n+2)[:n]; hdr=b""
    else: continue
    seen[subj]+=1
    if seen[subj] <= 2:
        print(f"== {subj} len={len(body)} hdr={hdr[:200]!r}")
        print("  hex:", body[:160].hex())
        print("  asc:", body[:160])
