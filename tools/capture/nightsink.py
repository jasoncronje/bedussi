#!/usr/bin/env python3
# Mac side of the night recorder. Runs nightrec.py on the hub over SSH and
# stores its stream as one gzip file per hour in <outdir>, reconnecting if the
# link drops. Stops after <hours>, or on Ctrl-C / SIGTERM.
# Usage: tools/capture/nightsink.py <hub> <outdir> [hours]
#   env: BEDUSSI_KEY (default ~/.ssh/bedussi_pod), BEDUSSI_PORT (default 8822)
import gzip, os, signal, subprocess, sys, time

hub, outdir = sys.argv[1], sys.argv[2]
end = time.time() + float(sys.argv[3] if len(sys.argv) > 3 else 12) * 3600
key = os.path.expanduser(os.environ.get("BEDUSSI_KEY", "~/.ssh/bedussi_pod"))
port = os.environ.get("BEDUSSI_PORT", "8822")
here = os.path.dirname(os.path.abspath(__file__))
hub_script = open(os.path.join(here, "nightrec.py"), "rb").read()
os.makedirs(outdir, exist_ok=True)
stop = False

def on_term(*_):
    global stop
    stop = True
signal.signal(signal.SIGTERM, on_term)

def log(msg):
    print(time.strftime("%H:%M:%S"), msg, flush=True)

out, hour, count = None, None, 0
try:
    while not stop and time.time() < end:
        proc = subprocess.Popen(
            ["ssh", "-i", key, "-p", port, "-o", "BatchMode=yes",
             "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4",
             f"root@{hub}", "python3 -u -"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        proc.stdin.write(hub_script)
        proc.stdin.close()
        log("connected")
        for line in proc.stdout:
            h = time.strftime("%Y%m%d-%H")
            if h != hour:
                if out:
                    out.close()
                out = gzip.open(os.path.join(outdir, f"night-{h}.txt.gz"), "ab")
                hour = h
            out.write(line)
            count += 1
            if count % 2000 == 0:
                out.flush()  # sync-flush so a killed run stays readable
            if count % 100000 == 0:
                log(f"{count} messages")
            if stop or time.time() >= end:
                break
        proc.terminate()
        proc.wait()
        if not stop and time.time() < end:
            log("link dropped, retrying in 10 s")
            time.sleep(10)
finally:
    if out:
        out.close()
    log(f"done, {count} messages")
