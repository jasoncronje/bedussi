#!/usr/bin/env python3
# Empty-bed temperature sweep (docs/PRESENCE.md). Steps the two sides in
# opposite directions, so bed temperature and time of day don't move together,
# and logs the hub's state once a minute. Run it under launchd (sweep.sh).
# Usage: tools/capture/sweep.py <hub url> <outdir> [minutes per step]
#   env: BEDUSSI_TOKEN_FILE (pairing JSON with "token"), BEDUSSI_PIN_FILE (curl pin)
import json, os, signal, subprocess, sys, time

hub, outdir = sys.argv[1].rstrip("/"), sys.argv[2]
step_s = float(sys.argv[3] if len(sys.argv) > 3 else 25) * 60
LEVELS = [-100, -50, 0, 50, 100]
token = json.load(open(os.environ["BEDUSSI_TOKEN_FILE"]))["token"]
pin = open(os.environ["BEDUSSI_PIN_FILE"]).read().strip()
os.makedirs(outdir, exist_ok=True)
stop = False

def on_term(*_):
    global stop
    stop = True
signal.signal(signal.SIGTERM, on_term)

def log(msg):
    print(time.strftime("%H:%M:%S"), msg, flush=True)

def call(path, body=None):
    args = ["curl", "-s", "-m", "10", "-k", "--pinnedpubkey", pin,
            "-H", f"Authorization: Bearer {token}", f"{hub}{path}"]
    if body is not None:
        args += ["-H", "Content-Type: application/json", "-d", json.dumps(body)]
    out = subprocess.run(args, capture_output=True, text=True).stdout
    try:
        return json.loads(out) if out else None
    except ValueError:
        return {"raw": out}

def command(cmd):
    reply = call("/v1/commands", cmd)
    if reply and reply.get("error"):
        log(f"command {cmd} failed: {reply}")

def hold(left, right):
    # Manual changes hold only until the schedule's next phase, so re-send
    # them every minute in case a profile's night moves a side.
    for zone, level in (("left", left), ("right", right)):
        command({"type": "setPower", "zone": zone, "isOn": True})
        command({"type": "setLevel", "zone": zone, "level": level})

rows = open(os.path.join(outdir, "sweep.jsonl"), "a")
start = time.time()
try:
    for i, left in enumerate(LEVELS):
        right = LEVELS[-1 - i]
        log(f"step {i + 1}/{len(LEVELS)}: left {left}, right {right}")
        until = start + (i + 1) * step_s
        while not stop and time.time() < until:
            hold(left, right)
            s = call("/v1/state") or {}
            rows.write(json.dumps({"ms": int(time.time() * 1000), "step": i + 1,
                                   "set": {"left": left, "right": right},
                                   **{k: s.get(k) for k in ("left", "right", "water", "room")}}) + "\n")
            rows.flush()
            time.sleep(min(60, max(0, until - time.time())))
        if stop:
            break
finally:
    for zone in ("left", "right"):
        command({"type": "setPower", "zone": zone, "isOn": False})
    log("both sides off" + (" (stopped early)" if stop else ", sweep done"))
