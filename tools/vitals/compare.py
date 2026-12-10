"""Compares a vitals-replay CSV with Eight Sleep's figures for the same night.

    python3 -I tools/vitals/compare.py ES_JSON REPLAY_CSV [--side left]

ES_JSON is one day from tools/eightsleep/pull.sh (captures/eightsleep/<user
id>/<date>.json); REPLAY_CSV is `vitals-replay --csv --all` over that night's
raw data. Prints Markdown: hourly means (local time of the session) for heart
rate, breathing and HRV (Eight Sleep's RMSSD against ours), then a summary.
Only windows inside Eight Sleep's session count.
"""

import argparse
import csv
import json
import math
import sys
from collections import defaultdict
from datetime import datetime
from zoneinfo import ZoneInfo


def ms_of(iso):
    return datetime.fromisoformat(iso.replace("Z", "+00:00")).timestamp() * 1000


def mean(v):
    return sum(v) / len(v) if v else float("nan")


def fmt(x, digits=1):
    return "-" if x is None or math.isnan(x) else f"{x:.{digits}f}"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("es_json")
    ap.add_argument("replay_csv")
    ap.add_argument("--side", default="left")
    a = ap.parse_args()

    session = json.load(open(a.es_json))["sessions"][0]
    tz = ZoneInfo(session.get("timezone") or "UTC")
    ts = session["timeseries"]
    t0 = ms_of(ts["heartRate"][0][0])
    t1 = ms_of(ts["heartRate"][-1][0]) + 300_000
    hour = lambda ms: datetime.fromtimestamp(ms / 1000, tz).strftime("%H")

    es = defaultdict(lambda: defaultdict(list))
    es_rmssd_5 = {}
    for key in ("heartRate", "rmssd", "nemeanRespiratoryRate"):
        for t, v in ts.get(key, []):
            if v is None:
                continue
            es[key][hour(ms_of(t))].append(v)
            if key == "rmssd":
                es_rmssd_5[ms_of(t)] = v

    ours = defaultdict(lambda: defaultdict(list))
    windows = defaultdict(int)
    first = {}
    hrv_points = []
    for r in csv.DictReader(open(a.replay_csv)):
        if r["side"] != a.side:
            continue
        st = int(r["start_ms"])
        if not t0 <= st < t1:
            continue
        h = hour(st)
        windows[h] += 1
        first.setdefault(h, st)
        for k in ("hr", "br", "hrv"):
            if r[k] != "-":
                ours[k][h].append(float(r[k]))
        if r["hrv"] != "-":
            hrv_points.append((st, float(r["hrv"])))

    hours = sorted(windows, key=first.get)
    print(f"Side {a.side}, {datetime.fromtimestamp(t0 / 1000, tz):%Y-%m-%d %H:%M} to "
          f"{datetime.fromtimestamp(t1 / 1000, tz):%H:%M} ({tz.key}).\n")
    print("| hour | ES HR | HR | HR coverage | ES breathing | breathing | diff | 2x / half windows | ES RMSSD | HRV |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    d_br, d_hr, d_hrv, doubles, halves = [], [], [], 0, 0
    for h in hours:
        e_hr, o_hr = mean(es["heartRate"][h]), mean(ours["hr"][h])
        e_br, o_br = mean(es["nemeanRespiratoryRate"][h]), mean(ours["br"][h])
        e_rm, o_hrv = mean(es["rmssd"][h]), mean(ours["hrv"][h])
        dbl = sum(1 for x in ours["br"][h] if not math.isnan(e_br) and x > 1.6 * e_br)
        hlf = sum(1 for x in ours["br"][h] if not math.isnan(e_br) and x < 0.65 * e_br)
        doubles += dbl
        halves += hlf
        for d, x, y in ((d_br, o_br, e_br), (d_hr, o_hr, e_hr), (d_hrv, o_hrv, e_rm)):
            if not (math.isnan(x) or math.isnan(y)):
                d.append(x - y)
        cov = len(ours["hr"][h]) / windows[h]
        print(f"| {h} | {fmt(e_hr)} | {fmt(o_hr)} | {cov:.0%} | {fmt(e_br)} | {fmt(o_br)} | "
              f"{'-' if math.isnan(o_br - e_br) else f'{o_br - e_br:+.1f}'} | {dbl} / {hlf} | {fmt(e_rm)} | {fmt(o_hrv)} |")

    # HRV per Eight Sleep 5-minute point: our mean over the same 5 minutes.
    pairs = []
    for t, v in es_rmssd_5.items():
        mine = [x for st, x in hrv_points if t <= st < t + 300_000]
        if mine:
            pairs.append((v, mean(mine)))
    r = float("nan")
    if len(pairs) > 2:
        xs, ys = zip(*pairs)
        mx, my = mean(xs), mean(ys)
        sx = math.sqrt(sum((x - mx) ** 2 for x in xs))
        sy = math.sqrt(sum((y - my) ** 2 for y in ys))
        if sx > 0 and sy > 0:
            r = sum((x - mx) * (y - my) for x, y in pairs) / (sx * sy)

    absmean = lambda d: mean([abs(x) for x in d])
    print()
    print(f"- Breathing, hourly: mean |diff| {fmt(absmean(d_br), 2)}, max {fmt(max(map(abs, d_br), default=float('nan')), 2)} "
          f"a minute (goal: every hour within 1.5). Windows reading 2x: {doubles}, half: {halves}.")
    print(f"- Heart rate, hourly: mean |diff| {fmt(absmean(d_hr), 2)} bpm.")
    print(f"- HRV, hourly: mean |diff| {fmt(absmean(d_hrv), 1)} ms. Per 5 min: {len(pairs)} points, "
          f"r = {fmt(r, 2)}, mean |diff| {fmt(absmean([y - x for x, y in pairs]), 1)} ms.")
    ok = d_br and max(map(abs, d_br)) <= 1.5
    print(f"- Breathing goal: {'met' if ok else 'NOT met'}.")


if __name__ == "__main__":
    sys.exit(main())
