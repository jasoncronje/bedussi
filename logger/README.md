# Bedussi data logger

Deep metrics mode (docs/AUTOPILOT.md): a small container on an always-on
machine that records everything the hub's sensors say, every night, without
anyone starting it. It replaces the Mac night recorder (`tools/capture/night.sh`,
now legacy).

- Pairs with the hub once, like a phone (`/v1/pair`), and pins the hub's
  certificate. The token stays in the state dir. Only read-only GETs after that.
- Streams `GET /v1/raw` (every `rawmem.>` message) into hourly raw files
  (format below).
- Streams `GET /v1/events` into `<data>/state/state-YYYYmmddTHHZ.jsonl.gz`,
  one `{"ms":…,"state":{…}}` line per state change (`ms` is when the logger
  got it).
- Archives what the hub prunes after 30 days (see below), and pulls Eight
  Sleep's nightly figures if it has the credentials.
- Resumes after the last stored record; the hub keeps 10 minutes, so a
  restart or short outage loses nothing. Unfillable gaps go to
  `<data>/gaps.log` (a hub restart shows there too: the hub's buffer starts
  empty). A hard kill can repeat up to 5 s of records.
- Reconnects forever.
- `GET :8080/health` answers 200 while a raw record and an events line
  (a state or the 15 s keepalive) arrived in the last 120 s and `/data` has at
  least 5 GB free (`BEDUSSI_MIN_FREE_GB`); else 503. The JSON says why
  (`problems`, `lastRecordAgeSeconds`, `eventsLineAgeSeconds`, `freeBytes`,
  `lastError`, and the archive and Eight Sleep status). The Docker
  healthcheck and Gatus use it.

Autopilot verdicts are not here yet: `RAW_CONSUMERS` in `bedussi_logger.py`
is the seam for them.

## Raw files

| Written | File name (hour) | Line |
|---|---|---|
| From 2026-12-10 | `raw/night-YYYYmmddTHHZ.txt.gz`, **UTC** hour | `<unix ms> <subject> <hex>` |
| Before | `raw/night-YYYYmmdd-HH.txt.gz`, local hour (TZ) | `HH:MM:SS <subject> <hex>` |

- `<unix ms>` is the hub's own timestamp for the message (`/v1/raw`), to the
  millisecond. The old `HH:MM:SS` was the logger's UTC time of day, to the
  second, with no date.
- `<subject>` is the NATS subject (`rawmem.<kind>`), `<hex>` the CBOR record
  as hex. Each record also carries its own `ts`.
- Every reader takes both lines: `presence-replay`, `vitals-replay`
  (they take the time from the record) and `tools/capture/cbordec.py` (prints
  `HH:MM:SS.mmm` UTC for new lines). The Mac recorders (`nightrec.py`,
  `natsrec.py`) still write the old line.
- Each file is a gzip of appended members; a file being written is readable
  up to its last flush (every 5 s).

## Hub archive

The hub drops its 10 s buckets and vitals after 30 days (sessions are kept).
Every 10 minutes, and at start, the logger saves what is missing:

- `hub/metrics-YYYY-MM-DD.json.gz`: one **local** day (TZ, 00:00 to 00:00;
  23 or 25 h on DST days) of `GET /v1/metrics`, written once the day has been
  over for an hour, for the last 28 days. A day already saved is not fetched
  again. `{"day","timeZone","fromMs","toMs","archivedMs","metrics":{…the hub's reply…}}`.
- `hub/sessions.jsonl`: every closed session from `GET /v1/sessions`, once
  each (by `id`), oldest first, as the hub gives it.

## Eight Sleep

The v2 reference (docs/IMPORT.md), pulled with `tools/eightsleep/pull.py`
(Eight Sleep's private app API; it can change without notice). Once a day
after 10:30 Pacific (`EIGHT_SLEEP_TZ`), the last 3 days, plus any days missed
since the last pull, go to `eightsleep/<user id>/<YYYY-MM-DD>.json`, Eight
Sleep's JSON unchanged. Re-pulling lets nights that were still processing get
their final figures. A failure retries an hour later.

It runs only with `EIGHT_SLEEP_USERNAME` and `EIGHT_SLEEP_PASSWORD` in the
container's environment: put them in `<state>/eightsleep.env` (mode 600,
never in git); the compose file loads it if it exists. Without them the
logger skips the pull. The last pull date is in `<state>/eightsleep.json`.

## Run it

```sh
cp .env.example .env        # set TZ and the paths
tools/hub/pair.sh           # prints a one-time bedussi://pair?... URL
# put it in .env as BEDUSSI_PAIR_URL, or in <state>/pair-url
docker compose up -d --build
docker compose logs -f
```

The build context is the repo root (the image also takes
`tools/eightsleep/pull.py`). The hub address, token and Eight Sleep login
never go in git: `.env`, `state/` and `data/` are git-ignored. If the hub's
address changes, set `BEDUSSI_HUB`.

## Deploy to a Docker host

```sh
logger/deploy.sh            # or: logger/deploy.sh <commit>
```

Ships the committed `logger/Dockerfile*`, `logger/bedussi_logger.py` and
`tools/eightsleep/pull.py` (with a `REVISION` file) into the host's build
folder, builds the image there, runs `docker compose up -d bedussi-logger` and waits for `/health`. Host, folder and compose file:
`BEDUSSI_DEPLOY_HOST`, `BEDUSSI_DEPLOY_DIR`, `BEDUSSI_COMPOSE_FILE` (the
project's main compose file); `BEDUSSI_DEPLOY_WRAP` prefixes the restart,
e.g. with a command that pauses monitoring alerts. The
host's compose service builds with `context: <that folder>` and
`dockerfile: logger/Dockerfile`.

## Tests

```sh
python3 -m unittest discover -s logger
```

## Read a night

```sh
gzcat data/raw/night-20261211T0*Z.txt.gz | cargo run -p presence --bin presence-replay -- -
python3 tools/capture/cbordec.py <(gzcat data/raw/night-20261211T03Z.txt.gz) | less
```
