#!/usr/bin/env python3
"""Pulls your nights from Eight Sleep's cloud into captures/, unchanged.

The v2 calibration reference: while the hub runs in shadow mode, Eight
Sleep's own figures for a night (stages, heart rate, HRV, breathing, bed
temperature) sit next to the raw sensor data `tools/capture/night.sh`
records for the same night. See docs/IMPORT.md.

Uses Eight Sleep's private app API (the same one the phone import uses). It
can change without notice. Credentials come from the environment only:
EIGHT_SLEEP_USERNAME and EIGHT_SLEEP_PASSWORD, injected by `pull.sh`.

Writes one file per day, Eight Sleep's JSON as it came:
    captures/eightsleep/<user id>/<YYYY-MM-DD>.json
A day already saved is written again, so a night that was still processing
gets its final figures on the next pull.

Usage: pull.py [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--tz America/Los_Angeles]
Defaults: the last 14 days, in the Mac's time zone.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from datetime import date, timedelta
from pathlib import Path

AUTH_URL = "https://auth-api.8slp.net/v1/tokens"
TRENDS_URL = "https://client-api.8slp.net/v1/users/{user}/trends"
# The Eight Sleep app's own client, as published in the open-source
# Home Assistant integration (pyEight).
CLIENT_ID = "0894c7f33bb94800a03f1f4df13a4f38"
CLIENT_SECRET = "f0954a3ed5763ba3d06834c73731a32f15f168f47d4f164751275def86db0c76"
CHUNK_DAYS = 31
ROOT = Path(__file__).resolve().parents[2]


def request(url: str, *, token: str | None = None, body: dict | None = None) -> dict:
    headers = {"Accept": "application/json", "User-Agent": "okhttp/4.12.0"}
    data = None
    if body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, data=data, headers=headers, method="POST" if data else "GET")
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            if e.code == 429 and attempt < 2:
                time.sleep(5 * (attempt + 1))
                continue
            sys.exit(f"pull: Eight Sleep answered {e.code} for {url.split('?')[0]}")
        except urllib.error.URLError as e:
            sys.exit(f"pull: could not reach Eight Sleep: {e.reason}")
    sys.exit("pull: Eight Sleep kept refusing (429)")


def login() -> tuple[str, str]:
    user = os.environ.get("EIGHT_SLEEP_USERNAME", "").strip()
    password = os.environ.get("EIGHT_SLEEP_PASSWORD", "")
    if not user or not password:
        sys.exit("pull: EIGHT_SLEEP_USERNAME and EIGHT_SLEEP_PASSWORD are not set (run through pull.sh)")
    reply = request(AUTH_URL, body={
        "client_id": CLIENT_ID,
        "client_secret": CLIENT_SECRET,
        "grant_type": "password",
        "username": user,
        "password": password,
    })
    token, user_id = reply.get("access_token"), reply.get("userId")
    if not token or not user_id:
        sys.exit("pull: Eight Sleep login returned no token")
    return str(token), str(user_id)


def local_zone() -> str:
    try:
        return os.path.realpath("/etc/localtime").split("zoneinfo/", 1)[1]
    except IndexError:
        return "UTC"


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--from", dest="start", type=date.fromisoformat, default=date.today() - timedelta(days=13))
    p.add_argument("--to", dest="end", type=date.fromisoformat, default=date.today())
    p.add_argument("--tz", default=local_zone())
    p.add_argument("--out", type=Path, default=ROOT / "captures" / "eightsleep")
    a = p.parse_args()
    if a.end < a.start:
        sys.exit("pull: --to is before --from")

    token, user_id = login()
    out = a.out / user_id
    out.mkdir(parents=True, exist_ok=True)
    saved = 0
    start = a.start
    while start <= a.end:
        end = min(start + timedelta(days=CHUNK_DAYS - 1), a.end)
        query = urllib.parse.urlencode({
            "tz": a.tz,
            "from": start.isoformat(),
            "to": end.isoformat(),
            "include-main": "false",
            "include-all-sessions": "true",
            "model-version": "v2",
        })
        days = request(f"{TRENDS_URL.format(user=user_id)}?{query}", token=token).get("days", [])
        for day in days:
            if isinstance(day, dict) and day.get("day"):
                path = out / f"{day['day']}.json"
                tmp = path.with_suffix(".tmp")
                tmp.write_text(json.dumps(day, indent=1, sort_keys=True))
                tmp.chmod(0o600)
                tmp.replace(path)
                saved += 1
        start = end + timedelta(days=1)
    print(f"pull: {saved} days from {a.start} to {a.end} ({a.tz}) in {out.relative_to(ROOT) if out.is_relative_to(ROOT) else out}")


if __name__ == "__main__":
    main()
