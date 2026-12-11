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
  `lastError`, and the archive and Eight Sleep status). Gatus uses it; the
  Docker healthcheck asks the recorder directly on `:8079/health`
  (`BEDUSSI_HEALTH_PORT`), the same answer without the web server in between.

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
  dashboard but can't keep a login (browsers make an exception only for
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
  the dashboard keeps `/`.
- **In the browser:** the app asks `/auth/session` first. Without
  `BEDUSSI_WEB_PASSWORD` it says web control is off; signed out, it shows
  its sign-in; a 401 from `/v1` (the session ran out, or the container
  restarted) brings the sign-in back. Settings has Sign out.

## Dashboard

The plain-JS logging dashboard (`dashboard.py`, `hubadmin.py`, `web/`) is
served by the web server with no login, as before, so publish port 8080 only
on the home network. Its page is at **`/dashboard`**, and also at `/` while
no web app is installed; once the image has one (or `BEDUSSI_WEB_ROOT` is set), `/` is the web app
and the dashboard is only at `/dashboard`. Its `/static/`, `/api/` and
`/files/` paths are unchanged. The web app's logging section replaces it
later (task 7 in the proposal). Only the Hub tab's install and rollback
write to the hub, and only with the admin token.

- **Status:** recording or not, seconds since the last record, the events
  stream, raw MB in the last hour and today, free disk, the last gaps from
  `gaps.log`, uptime and revision, the hub archive and Eight Sleep results.
- **Nights:** one row per night: in-bed time and exits (archived hub
  sessions, else the presence states), raw coverage and gaps, sizes, and
  links to download that night's raw and state files.
- **A night:** charts from 18:00 to 12:00 on one time axis: presence
  (capacitance, with the in-bed stretches shaded), bed surface and room
  temperature, target and current level, water temperature, and the hub's
  heart rate, breathing and HRV with Eight Sleep's `heartRate`,
  `nemeanRespiratoryRate` and `rmssd` on top. Alarms, heating on/off,
  schedule edits and hub mode changes are marked.

- **Hub:** diagnostics and software updates.
  - Checks from the hub's live state: bed controller (`frank`) and its
    heartbeat, sensor messages, water (empty, needs priming), each side's
    sensors and temperatures, the hub's clock, Base, speaker, room and the
    last daily prime. Also version, mode, running since, the hub's clock
    against the logger's, database size, paired devices and the last 200 log
    lines (Problems only filter). Refreshes every 30 s.
  - The update status (`GET /v1/update`), and the newest release for the
    hub's channel from GitHub Releases (**Check for updates**, at most once a
    minute, else cached 30 minutes; GitHub allows 60 calls an hour).
  - **Install** and **Go back** follow the app's flow (docs/API.md, Updates):
    the logger downloads the binary, checks its size and SHA-256 against the
    manifest, uploads it, hands over the manifest (the hub checks the
    signature) and follows the restart until the hub says `installed` or
    `rolledBack`. Each asks for a second click. They need
    `BEDUSSI_ADMIN_TOKEN` in the container, typed once into the page (kept
    in that browser); without it the section is view-only. The bed keeps its
    setting while the hub restarts; the raw and events streams reconnect and
    resume.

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
| `/dashboard` (and `/` without a web app) | the page (`#/status`, `#/nights`, `#/night/<day>`) |
| `/api/status`, `/api/nights`, `/api/night/<day>` | the page's JSON |
| `/api/hub`, `/api/hub/update` | diagnostics; update status, offer and progress |
| `POST /api/hub/update/check` | look for a release (no token) |
| `POST /api/hub/update/install`, `.../rollback` | `X-Admin-Token` header; install takes `{"version"}` |
| `/files/raw/<name>`, `/files/state/<name>` | one hour file, as stored |

Charts use uPlot 1.6.31 (MIT), vendored in `web/vendor/uplot/` with its
licence; nothing loads from the internet.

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
`logger/bedussi_logger.py`, `logger/webserver.py`, `logger/dashboard.py`, `logger/hubadmin.py`, `logger/web/` and `tools/eightsleep/pull.py` (with a `REVISION` file), plus the
Expo web export it builds locally into `logger/webapp/` (Web app, above;
needs `expo/node_modules`, and HEAD with `expo/` and `hub-client/` clean),
into the host's build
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
