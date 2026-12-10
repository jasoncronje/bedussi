# Bedussi data logger

Deep metrics mode (docs/AUTOPILOT.md): a small container on an always-on
machine that records everything the hub's sensors say, every night, without
anyone starting it. It replaces the Mac night recorder (`tools/capture/night.sh`,
now legacy).

- Pairs with the hub once, like a phone (`/v1/pair`), and pins the hub's
  certificate. The token stays in the state dir.
- Streams `GET /v1/raw` (every `rawmem.>` message) into
  `<data>/raw/night-YYYYmmdd-HH.txt.gz`, in the night recorder's
  `HH:MM:SS subject hex` line format (UTC times), so `cbordec.py`,
  `presence-replay` and `vitals-replay` read it unchanged.
- Streams `GET /v1/events` into `<data>/state/state-YYYYmmdd-HH.jsonl.gz`,
  one `{"ms":…,"state":{…}}` line per state change.
- Resumes after the last stored record; the hub keeps 10 minutes, so a
  restart or short outage loses nothing. Unfillable gaps go to
  `<data>/gaps.log`. A hard kill can repeat up to 5 s of records.
- Reconnects forever.
- `GET :8080/health` answers 200 while a raw record arrived in the last
  120 s, else 503, with JSON saying why (`lastRecordAgeSeconds`,
  `rawConnected`, `lastError`, ...). The Docker healthcheck and Gatus use it.

Autopilot verdicts are not here yet: `RAW_CONSUMERS` in `bedussi_logger.py`
is the seam for them.

## Run it

```sh
cp .env.example .env        # set TZ and the paths
tools/hub/pair.sh           # prints a one-time bedussi://pair?... URL
# put it in .env as BEDUSSI_PAIR_URL, or in <state>/pair-url
docker compose up -d --build
docker compose logs -f
```

The hub address and token never go in git: `.env`, `state/` and `data/` are
git-ignored. If the hub's address changes, set `BEDUSSI_HUB`.

## Read a night

```sh
gzcat data/raw/night-20261210-0*.txt.gz | cargo run -p presence --bin presence-replay -- -
python3 tools/capture/cbordec.py <(gzcat data/raw/night-20261210-03.txt.gz) | less
```
