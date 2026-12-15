# Bedussi data logger

Deep metrics mode (docs/AUTOPILOT.md): a small container on an always-on
machine that records everything the hub's sensors say, every night, without
anyone starting it. It replaces the Mac night recorder (`tools/capture/night.sh`,
now legacy).

- Pairs with the hub once, like a phone (`/v1/pair`), and pins the hub's
  certificate. The token stays in the state dir. Only read-only GETs after
  that, except hub updates started from the Hub page (below).
- Streams `GET /v1/raw` (every `rawmem.>` message) into hourly raw files
  (format below).
- Streams `GET /v1/events` into `<data>/state/state-YYYYmmddTHHZ.jsonl.gz`,
  one `{"ms":…,"state":{…}}` line per state change (`ms` is when the logger
  got it).
- Streams `GET /v1/serial` (frank's STM32 serial traffic, when the hub's
  serial tap is on: docs/notes/serial-tap.md) into hourly
  `<data>/serial/serial-YYYYmmddTHHZ.txt.gz`, same line format as raw, with
  its own cursor (`<state>/serial-cursor.json`). Not part of `/health`; a hub
  without the route (404) is asked again every 10 minutes. `BEDUSSI_SERIAL=0`
  turns it off.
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
  `lastError`, and the archive and Eight Sleep status). Gatus monitors this endpoint.
- Docker probes `GET :8080/auth/session` without a login. Traefik keeps the
  desktop app available when the Pod goes offline or recording stops.
  Docker reports web availability only. Use `/health` for recording status.

## Two processes

The container runs `run.py`, which starts two processes:

- **Recorder** (`bedussi_logger.py`): everything above. It serves only
  `/health`, on port 8079. If it exits, `run.py` stops the web server and
  exits with its code, and Docker restarts the container.
- **Web server** (`webserver.py`): port 8080, everything below, and `/health`
  passed through from the recorder unchanged (503 "recorder not answering"
  if the recorder doesn't answer). If it exits, `run.py` starts it again
  (1 s, doubling to 60 s while it keeps failing); recording carries on. It
  asks the kernel to kill it first if the container runs out of memory.

A supervisor in one image rather than a second compose service: the host's
compose file and `deploy.sh` keep one service, one image and the same port,
and both processes share `/state` (the hub token) and `/data` without new
volumes. The memory limit went from 128 MB to 192 MB for the second process.

## Web app (control from a browser)

The Expo app's web build (docs/proposals/android-and-web.md) runs here,
because a browser can't pin the hub's self-signed certificate. The browser
trusts the reverse proxy's certificate; the web server pins the hub's
certificate (as the recorder does) and adds the hub token itself. The token
never reaches the browser.

- **Login:** one password, `BEDUSSI_WEB_PASSWORD`. Unset or empty: the
  control part is off (`/v1` and login answer 503), not open.
  `POST /auth/login {"password"}` sets a session cookie (`HttpOnly`,
  `Secure`, `SameSite=Strict`, 30 days); `POST /auth/logout` ends it;
  `GET /auth/session` says `{"enabled","loggedIn"}`. Sessions live in the web
  server's memory: a restart or deploy logs everyone out, and so does a
  password change (it needs a restart).
- **HTTPS only:** the cookie is `Secure`, so serve port 8080 through an HTTPS
  reverse proxy with a LAN-only name. Plain `http://<address>:8080` shows the
  sign-in but can't keep a login (browsers make an exception only for
  `localhost`).
- **Rate limit:** 10 failed logins per client address, and 30 from
  everyone, per 10 minutes; after that 429 with `Retry-After`, even for the
  right password. Behind a reverse proxy every client has the proxy's
  address, so the limit is shared.
- **CSRF:** besides `SameSite=Strict`, every POST, PUT, PATCH and DELETE
  (login, logout, `/v1`) needs an `Origin` that matches `Host` or
  `X-Forwarded-Host`; a proxy that rewrites both can list the site in
  `BEDUSSI_WEB_ORIGINS` (`https://bedussi.lan`, comma-separated).
- **`/v1/*`** goes to the hub unchanged: method, path, query, body
  (streamed, up to 64 MB for update uploads) and status. `/v1/events` is
  streamed as it arrives, never buffered (`X-Accel-Buffering: no` for nginx).
  Request headers passed on: `Content-Type`, `Accept`, `Last-Event-ID`,
  `If-None-Match`, `If-Match`; the browser's cookies and `Authorization`
  are dropped. Response headers passed back: `Content-Type`,
  `Cache-Control`, `ETag`, `Last-Modified`, `Retry-After`,
  `Content-Disposition`, `Location`. Without a session: 401. Hub down or the
  wrong certificate: 502. Not paired yet: 503.
- **The app's files:** the image carries the Expo web export at
  `/app/webapp`. `deploy.sh` builds it on the deploying machine
  (`npx expo export -p web` in `expo/`) and ships it with the logger, so a
  deploy always matches the commit: it refuses when `expo/` or `hub-client/`
  has uncommitted or untracked changes, or when the ref isn't `HEAD`
  (`BEDUSSI_DEPLOY_NO_WEB=1` deploys without the web app). In git,
  `logger/webapp/` holds only `.keep`; a hand build (`docker compose build`)
  without a copied export has no web app. `BEDUSSI_WEB_ROOT`, if set, wins
  over the built-in export (a mounted folder, for trying a build without
  rebuilding the image); empty counts as unset. Paths are served from it (`/x` also tries
  `x.html` and `x/index.html`); an unknown path without a file extension gets
  `index.html` so the app's router takes it; a missing file with an
  extension is 404. `/_expo/static/` is cached for a year (hashed names),
  everything else revalidates. Without a root (or one with no `index.html`)
  `/` answers a line of plain text saying no web app is installed.
- **In the browser:** the app asks `/auth/session` first. Without
  `BEDUSSI_WEB_PASSWORD` it says web control is off; signed out, it shows
  its sign-in; a 401 from `/v1` (the session ran out, or the container
  restarted) brings the sign-in back. Settings has Sign out.

## Logger data in the web app

The old plain-JS dashboard page (`/dashboard`, `logger/web/`) is gone; the
web app shows the same data in its desktop layout (a sidebar from 1024 px
wide): **Nights**, a night's detail, **Recording** and **Hub**. The data
comes from `dashboard.py` and `hubadmin.py` under `/api/` and `/files/`,
which need the web session when `BEDUSSI_WEB_PASSWORD` is set (401 JSON
otherwise), like `/v1`; POSTs also need this site's Origin. Without a
password the web app is off and these paths stay open on the home network,
as before. `/health` is always open (Gatus). Only the Hub page's install and
rollback write to the hub, and only with the admin token.

- **Recording** (`/api/status`): recording or not, seconds since the last
  record, the events stream, raw MB in the last hour and today, free disk,
  the last gaps from `gaps.log`, uptime and revision, the hub archive and
  Eight Sleep results. The sidebar's footer shows recording and its rate.
- **Nights** (`/api/nights`, merged with the hub's sessions): one row per
  night for the chosen profile: in-bed time and heart rate. Above the table,
  once a night is scored, **Sleep detection**: the detector's tally against
  Eight Sleep (`sleepShadow`, see "Sleep detection" below).
- **A night** (`/api/night/<day>`): figures, then calm charts from 18:00 to
  12:00 on one time axis for the chosen profile's side (a whole-bed profile
  averages the two): in bed, asleep, Night to Dawn, movement, heating level,
  bed temperature, heart rate, breath rate and HRV. Marks (alarms, heating
  on/off, schedule edits, hub mode, Night and Dawn), gaps, and the night's
  raw and state files to download. Asleep and Night to Dawn are the sleep
  detector's (below); a night from before it ran has neither row.
- **Hub** (`/api/hub`): the app's own Hub screen plus the checks from the
  hub's live state: bed controller (`frank`) and its heartbeat, sensor
  messages, water (empty, needs priming), each side's sensors and
  temperatures, the hub's clock, Base, speaker, room and the last daily
  prime. The sidebar's footer shows how many checks fail.
  - The logger's update section: the update status (`GET /v1/update`), and
    the newest release for the hub's channel from GitHub Releases (**Check
    for updates**, at most once a minute, else cached 30 minutes; GitHub
    allows 60 calls an hour).
  - **Install** and **Go back** follow the app's flow (docs/API.md, Updates):
    the logger downloads the binary, checks its size and SHA-256 against the
    manifest, uploads it, hands over the manifest (the hub checks the
    signature) and follows the restart until the hub says `installed` or
    `rolledBack`. Each asks to confirm. They need `BEDUSSI_ADMIN_TOKEN` in
    the container, typed once into the page (kept in that browser); without
    it the section is view-only. The bed keeps its setting while the hub
    restarts; the raw and events streams reconnect and resume.

A night is keyed by its evening's local date (TZ) and owns the files from
12:00 that day to 12:00 the next. Its summary (30 s bins, about 100 kB
gzipped) is cached in `<data>/summary/<YYYY-MM-DD>.json` and rebuilt when
an input file changes; each finished hour file's digest is cached in
`<data>/summary/hours/`, so tonight's page re-reads only the current hour.
A thread keeps every night's summary current. For a night whose metrics
day isn't archived yet, the hub's vitals come from one read-only
`GET /v1/metrics` and that summary is rebuilt after 10 minutes.
Downloads serve only raw and state hour files under the data dir.

| Path | |
|---|---|
| `/api/status`, `/api/nights`, `/api/night/<day>` | recording status, nights, one night's summary |
| `/api/hub`, `/api/hub/update` | diagnostics; update status, offer and progress |
| `POST /api/hub/update/check` | look for a release (no admin token) |
| `POST /api/hub/update/install`, `.../rollback` | `X-Admin-Token` header; install takes `{"version"}` |
| `/files/raw/<name>`, `/files/state/<name>` | one hour file, as stored |

## Sleep detection

`sleepdetect.py` is Autopilot's first sleep/wake detector
([docs/AUTOPILOT.md](../docs/AUTOPILOT.md)): asleep or awake per side from
movement and breathing regularity in the raw piezo feed. The recorder runs it
on the live feed (`RAW_CONSUMERS` and `STATE_CONSUMERS` in
`bedussi_logger.py`). `BEDUSSI_SLEEP=0` turns it off.

**What reaches the hub:** asleep or awake per side in bed, about every 30 s
(`POST /v1/sleep/verdicts`, [docs/API.md](../docs/API.md) "Follow sleep").
The hub acts on it only for a profile whose night has "follow sleep" on:
Night then starts at sleep. For every other profile it is shadow mode: files
and log lines, nothing on the bed changes. `BEDUSSI_SLEEP_VERDICTS` picks
the rule whose verdicts are posted (default `still-15`; `baseline-1`,
`still-20`, `move-only`), `off` posts nothing. A hub from before the route
answers 404; the logger says so once and keeps trying. `/health` shows the
rule, how many verdicts went out and the last error (`sleepShadow.verdicts`).

- **What it logs:** when the sleeper got in, fell asleep, woke and slept
  again, and when the hub *would have* switched to Night (the moment the
  first sleep onset is known, 10 minutes after it began) and to Dawn (the
  profile's "dawn after" minutes after onset, pushed back by wakes of 10
  minutes or more, by at most 60), next to when the clock schedule really
  switched. The rules and their sources are at the top of `sleepdetect.py`.
- **Where:**
  - `docker logs bedussi-logger | grep "sleep shadow"`, and the same lines in
    `<data>/sleep/shadow.log`.
  - `<data>/sleep/<night>.json`: per side the onset, would-be Night and Dawn,
    final wake, asleep stretches and a label per 30 s epoch (`o` out of bed,
    `w` awake, `s` asleep, `-` no data), and the clock schedule's own Night
    and Dawn. Saved every 5 minutes and at each event.
  - `/api/night/<day>` has it as `sleep`, with `score`: the onset and wake
    error in minutes against Eight Sleep once its night is pulled (positive:
    we were later), and `onsetWithinLimit` (10 minutes).
  - `/api/nights` has `sleepShadow`: the last 14 scored nights and how many
    were within 10 minutes. Going live needs 12 of 14.
  - `/health` has `sleepShadow`: running or not, epochs so far, faults. No
    sleep data (that page is open).
- **In the web app** (`expo/src/desktop/`, the logic in `sleepVerdict.ts`,
  tests: `node --test src/desktop/` in `expo/`):
  - **A night** has an **Asleep** lane under In bed: the asleep stretches of
    the profile's side (a whole-bed profile reads the side that slept), the
    time asleep, and the onset error in words ("4 min after Eight Sleep")
    once Eight Sleep's night is in. A stretch still open ends at the
    detector's last save. In bed but never asleep reads "No sleep seen".
  - Under it, **Night to Dawn** on two tracks to compare: *By sleep* (accent),
    from when the hub would have switched to Night to when it would have
    switched to Dawn, and *By clock* (ink), when the clock schedule did. Each
    end has a tick; the times are in the row's label. A Night with no Dawn
    runs on, fainter, to the end of time in bed. The four times are also in
    the night's Marks list ("Night by sleep, asleep since 23:31").
  - **Nights** has the **Sleep detection** panel: "9 of 11" nights within 10
    minutes, the 12 of 14 pass mark, one cell per scored night with its
    onset error in minutes (+ later, − earlier) and a tick or a cross, and
    how the other onset rules did on the same nights. A side's profile
    counts its side's nights. A cell opens the night.
  - Nothing is drawn for a night without `sleep`, or before any night is
    scored.
- **Other onset rules, scored beside it.** The same epochs also go through
  `VARIANTS` in `sleepdetect.py`: 15 and 20 still minutes for the night's
  first onset instead of 10 (`still-15`, `still-20`), and the baseline
  without its breathing condition (`move-only`). They log nothing; each
  night's file has them under `variants`, `/api/night/<day>` scores them
  (`sleep.variants.<name>.score`) and `/api/nights` tallies them
  (`sleepShadow.variants`). The nights decide which rule goes live. A longer
  stretch is also a later verdict: Night would start 15 or 20 minutes after
  the onset, not 10.
- **After a restart** the detector replays tonight's files, so the night's
  onset survives a deploy. That takes up to a minute for a full night, so
  it runs in a thread beside the feeds: recording and `/health` start at
  once, the detector keeps the live records meanwhile and takes them when
  the replay is done (records the files already had change nothing).
  `/health` has `sleepShadow.catchingUp` while it runs; no verdict goes to
  the hub until it is done. If the replay fails, the detector starts from
  now.
- **Replay any recorded night** (the evening's date) and score it:

  ```sh
  tools/sleep/score-night.sh 2026-12-10            # on the Docker host, in the container
  python3 logger/sleepdetect.py replay 2026-12-10 --data <data dir> [--write] [--json]
  ```

  `--write` saves the result as `<data>/sleep/<night>.json`, which is how a
  night from before the detector gets its score. About 10 s of one core a
  night.
- **Movement.** A night's summary has `series["left.movement"]` and
  `["right.movement"]`: the share of each 30 s the sleeper was moving, 0 to
  1, the hub's `movement` metric (docs/API.md). From the hub's points when
  it reports them (hubs from 2026-12-11); otherwise from the detector's
  saved night, which counts the same movement seconds in the raw files.
  `sources.movement` says which (`hub`, `raw` or null). A night from before
  the detector gets its movement from `replay --write` too.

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

Outside Docker: `python3 logger/run.py` runs both processes;
`python3 logger/bedussi_logger.py` records only.

The build context is the repo root (the image also takes
`tools/eightsleep/pull.py`). The hub address, token, web password and Eight
Sleep login never go in git: `.env`, `state/` and `data/` are git-ignored. If the hub's
address changes, set `BEDUSSI_HUB`.

## Deploy to a Docker host

```sh
logger/deploy.sh            # or: BEDUSSI_DEPLOY_NO_WEB=1 logger/deploy.sh <commit>
```

Ships the committed `logger/Dockerfile*`, `logger/run.py`,
`logger/bedussi_logger.py`, `logger/webserver.py`, `logger/dashboard.py`, `logger/hubadmin.py`, `logger/sleepdetect.py` and `tools/eightsleep/pull.py` (with a `REVISION` file), plus the
Expo web export it builds locally into `logger/webapp/` (Web app, above;
needs `expo/node_modules`, and HEAD with `expo/` and `hub-client/` clean),
into the host's build
folder and builds the image there. Docker Compose waits for the web server with
`up -d --wait --wait-timeout 120 bedussi-logger`. The script then waits for
`/health` to return 200. If the Pod is intentionally offline, run
`BEDUSSI_DEPLOY_POD_OFFLINE=1 logger/deploy.sh` to skip only the wait for recording.

Host, folder and compose file:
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
