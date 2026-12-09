# Cutover probe: replace Eight Sleep's dac on dac.sock, drive frank, restore.
# Always restores dac.service on exit. Run as root on the hub.
import os, socket, subprocess, sys, time
SOCK = "/persistent/deviceinfo/dac.sock"
LOG = open(sys.argv[1], "a", buffering=1)
def log(*a): LOG.write(time.strftime("%H:%M:%S ") + " ".join(str(x) for x in a) + "\n")
def sh(c): r = subprocess.run(c, shell=True, capture_output=True, text=True); log("$", c, "->", r.returncode, (r.stdout + r.stderr).strip()[:300]); return r

srv = None; conn = None
def serve():
    global srv
    try: os.unlink(SOCK)
    except FileNotFoundError: pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); srv.bind(SOCK); os.chmod(SOCK, 0o777); srv.listen(1)
    log("listening on", SOCK)
def accept(limit):
    global conn
    srv.settimeout(limit); t = time.time()
    conn, _ = srv.accept(); conn.settimeout(5)
    log(f"frank connected after {time.time()-t:.1f}s")
def req(num, arg=None):
    frame = f"{num}\n\n" if arg is None else f"{num}\n{arg}\n\n"
    conn.sendall(frame.encode()); buf = b""; t = time.time()
    while b"\n\n" not in buf and time.time() - t < 5:
        try: d = conn.recv(4096)
        except socket.timeout: break
        if not d: log("frank closed"); break
        buf += d
    log(f"> {frame!r} < {buf!r}"); return buf
def close_all():
    global srv, conn
    for s in (conn, srv):
        try: s and s.close()
        except Exception: pass
    conn = srv = None
    try: os.unlink(SOCK)
    except FileNotFoundError: pass
def restore():
    close_all()
    sh("systemctl start dac.service")
    log("restored dac.service")

try:
    sh("systemd-run --unit=bedussi-deadman --on-active=20min /bin/systemctl start dac.service")
    sh("systemctl stop dac.service"); time.sleep(2)
    serve(); accept(120)
    req(14)
    req(11, "-20"); req(9, "600")          # left on at -20 (app -2) for 10 min
    for _ in range(12): time.sleep(5); req(14)
    log("Q7: dropping dac.sock entirely for 90s with left on")
    close_all(); time.sleep(90)
    serve(); accept(120)
    req(14)
    req(9, "0"); req(11, "0")              # left off
    for _ in range(4): time.sleep(5); req(14)
    log("probe done")
except Exception as e:
    log("ERROR", repr(e))
finally:
    restore()
    time.sleep(35)
    sh("systemctl is-active dac.service frank.service")
    sh("ss -xp | grep dac.sock")
    sh("systemctl stop bedussi-deadman.timer")
