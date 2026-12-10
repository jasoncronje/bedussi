#!/usr/bin/env python3
"""The container's entry point: the recorder and the web server, two processes.

- bedussi_logger.py records. If it exits, this stops the web server and exits
  with its code, so Docker restarts the container as before.
- webserver.py serves the dashboard, the web app and the /v1 pass-through. If
  it exits, it is started again (after 1 s, doubling to 60 s while it keeps
  dying young); recording carries on meanwhile.

SIGTERM and SIGINT go to both; the recorder saves its cursor and exits.

Standard library only.
"""
import os, signal, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
WEB_MAX_DELAY_S = 60
WEB_HEALTHY_S = 60  # a web server that ran this long resets the restart delay


def log(msg):
    print(time.strftime("%Y-%m-%d %H:%M:%S"), "run:", msg, flush=True)


def start(name):
    return subprocess.Popen([sys.executable, "-u", os.path.join(HERE, name)])


def main():
    rec = start("bedussi_logger.py")
    web, web_started, next_start, delay = None, 0.0, 0.0, 1
    stopping = False

    def on_term(sig, _):
        nonlocal stopping
        stopping = True
        for p in (rec, web):
            if p and p.poll() is None:
                p.send_signal(sig)
    signal.signal(signal.SIGTERM, on_term)
    signal.signal(signal.SIGINT, on_term)

    while rec.poll() is None:
        now = time.time()
        if not stopping and web is not None and web.poll() is not None and next_start == 0:
            ran = now - web_started
            if ran >= WEB_HEALTHY_S:
                delay = 1
            log(f"web server exited ({web.returncode}) after {ran:.0f} s; restarting in {delay} s")
            next_start = now + delay
            delay = min(delay * 2, WEB_MAX_DELAY_S)
        if not stopping and (web is None or (web.poll() is not None and now >= next_start)):
            web, web_started, next_start = start("webserver.py"), now, 0
        time.sleep(0.5)
    log(f"recorder exited ({rec.returncode})")
    if web and web.poll() is None:
        web.terminate()
        try:
            web.wait(10)
        except subprocess.TimeoutExpired:
            web.kill()
    sys.exit(rec.returncode)


if __name__ == "__main__":
    main()
