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
gets its final figures on the next pull. The data logger (logger/) imports
`pull()` to do this daily on its own.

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
_HERE = Path(__file__).resolve()
ROOT = _HERE.parents[2] if len(_HERE.parents) > 2 else _HERE.parent  # repo root, when run from it


class PullError(Exception):
    """Eight Sleep could not be reached, refused, or said nothing usable."""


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
            raise PullError(f"Eight Sleep answered {e.code} for {url.split('?')[0]}") from None
        except (urllib.error.URLError, TimeoutError) as e:
            raise PullError(f"could not reach Eight Sleep: {getattr(e, 'reason', e)}") from None
    raise PullError("Eight Sleep kept refusing (429)")


def credentials() -> tuple[str, str] | None:
    """EIGHT_SLEEP_USERNAME and EIGHT_SLEEP_PASSWORD, or None if either is unset."""
    user = os.environ.get("EIGHT_SLEEP_USERNAME", "").strip()
    password = os.environ.get("EIGHT_SLEEP_PASSWORD", "")
    return (user, password) if user and password else None


def login() -> tuple[str, str]:
    creds = credentials()
    if not creds:
        raise PullError("EIGHT_SLEEP_USERNAME and EIGHT_SLEEP_PASSWORD are not set (run through pull.sh)")
    user, password = creds
    reply = request(AUTH_URL, body={
        "client_id": CLIENT_ID,
        "client_secret": CLIENT_SECRET,
        "grant_type": "password",
        "username": user,
        "password": password,
    })
    token, user_id = reply.get("access_token"), reply.get("userId")
    if not token or not user_id:
        raise PullError("Eight Sleep login returned no token")
    return str(token), str(user_id)


def local_zone() -> str:
    try:
        return os.path.realpath("/etc/localtime").split("zoneinfo/", 1)[1]
    except IndexError:
        return "UTC"


def pull(start: date, end: date, tz: str, out_root: Path) -> tuple[int, Path]:
    """Saves each day from start to end (inclusive) as out_root/<user id>/<day>.json.

    Returns (days saved, the user's folder). Raises PullError.
    """
    token, user_id = login()
    out = out_root / user_id
    out.mkdir(parents=True, exist_ok=True)
    saved = 0
    while start <= end:
        chunk_end = min(start + timedelta(days=CHUNK_DAYS - 1), end)
        query = urllib.parse.urlencode({
            "tz": tz,
            "from": start.isoformat(),
            "to": chunk_end.isoformat(),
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
        start = chunk_end + timedelta(days=1)
    return saved, out


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--from", dest="start", type=date.fromisoformat, default=date.today() - timedelta(days=13))
    p.add_argument("--to", dest="end", type=date.fromisoformat, default=date.today())
    p.add_argument("--tz", default=local_zone())
    p.add_argument("--out", type=Path, default=ROOT / "captures" / "eightsleep")
    a = p.parse_args()
    if a.end < a.start:
        sys.exit("pull: --to is before --from")
    try:
        saved, out = pull(a.start, a.end, a.tz, a.out)
    except PullError as e:
        sys.exit(f"pull: {e}")
    print(f"pull: {saved} days from {a.start} to {a.end} ({a.tz}) in {out.relative_to(ROOT) if out.is_relative_to(ROOT) else out}")


if __name__ == "__main__":
    main()
