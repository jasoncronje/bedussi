# Hub API (v1)

`bedussi-hub` serves this local API to the iOS app, over HTTPS on port 8790.

The hub runs in one of two modes, stored in `/persistent/bedussi/mode`:

| Mode | Who runs the bed | What the hub does |
|---|---|---|
| **shadow** | Eight Sleep's software | Reads the Pod's NATS bus and serves the state. Commands answer 409. |
| **control** | The hub. Eight Sleep's `dac` is stopped and masked. | Serves `dac.sock`, polls `frank` once a second and runs temperature commands. |

Switch with `tools/hub/takeover.sh` and `tools/hub/restore.sh`. `frank` keeps the bed as it is during the switch and if the hub program stops (`captures/2026-12-08/cutover/FINDINGS.md`).

## Security (PRD 5.11)

- **TLS only.** The hub makes a self-signed ECDSA P-256 certificate on first start (`/persistent/bedussi/tls/`). The app does not validate it against a CA; it pins the certificate's SHA-256 from the pairing QR code and refuses any other. Plain HTTP gets no answer.
- **QR pairing.** A pairing code is 128 random bits, works once, and expires after 10 minutes. The hub stores only its SHA-256.
- **A token per phone.** Pairing returns a 256-bit token the phone keeps in the Keychain. The hub stores only its SHA-256 (`devices.json`, mode 600). Every route except `/v1/health` and `/v1/pair` needs `Authorization: Bearer <token>`; anything else gets 401 on every path.
- **Revocation.** Any paired phone can list devices and remove one; its token stops working at once.
- **LAN only.** The hub opens no port to the internet and uses no relay.
- **Discovery proves nothing.** What the hub advertises on the LAN ([Discovery](#discovery-bonjour)) is a hint for finding it. Anyone on the LAN can advertise the same; the certificate pin and the token are what an app trusts.

### Pairing flow

1. Show a QR code: `tools/hub/pair.sh` (first phone, from the Mac), or `POST /v1/pairing-codes` from an already-paired phone.
2. The QR holds:

   ```text
   bedussi://pair?host=<ip>&port=8790&fp=<sha256 of cert DER, hex>&code=<32 hex>&name=<hub name>
   ```

3. The app connects to `https://<host>:<port>`, accepts the server only if SHA-256(leaf certificate DER) equals `fp`, and sends:

   ```text
   POST /v1/pair {"code": "<code>", "deviceName": "Alex's iPhone"}
   ```

4. The reply is `{"deviceId": "...", "token": "<64 hex>"}`. The app stores `host`, `port`, `fp` and `token`, and pins `fp` on every later connection.

### Pairing by hand

For a phone that can't scan the QR, `tools/hub/pair.sh` also prints:

```text
Address 192.168.1.50:8790 · code 123456 · check A1B2 C3D4
```

1. The user types the address (port defaults to 8790) and the 6-digit code.
2. The app calls `GET /v1/health` without a pin, hashes the leaf certificate (SHA-256 of the DER) and shows its first 8 hex characters, upper case, as `A1B2 C3D4`. The user compares it with the Mac's `check`. `name` in the health reply labels the hub.
3. Only after the user confirms does the app send `POST /v1/pair {"code": "123456", ...}`, pinning that fingerprint. The replies are the same as for the long code.

Each pairing code has a short twin (`shortCode`): 6 decimal digits, one use, the same 10-minute life, independent of the long code.

**Guessing limit:** after 5 wrong codes in a row (any code, short or long), every outstanding short code is voided; long codes keep working. A successful pairing or a new code starts the count again. Every wrong code also waits 250 ms.

### Pinning on iOS

On iOS this means a `URLSessionDelegate` that handles `NSURLAuthenticationMethodServerTrust`: take the leaf certificate from the `SecTrust`, hash its DER with SHA-256, compare with `fp`, and use `.useCredential` only on a match. Hostname and CA checks are skipped by design; the pin replaces them.

### Pairing with curl

`tools/hub/pair.sh` prints the URL. `bedussi-hub pair` on the hub prints `url`, `host`, `port`, `fingerprint`, `code`, `shortCode`, `expiresMs` and `spkiPin` for `curl -k --pinnedpubkey sha256//...`.

## Discovery (Bonjour)

The hub advertises itself on the LAN over mDNS / DNS-SD, so an app or Home Assistant can find it without an address typed in (`crates/bedussi-hub/src/mdns.rs`). It does so in shadow and control mode. Finding is all it is for: pairing stays by QR code (or by hand), and every route still needs a token.

| Record | Value |
|---|---|
| Service type | `_bedussi._tcp.local` |
| Instance | `<hub name> <first 4 hex of the certificate's SHA-256, upper case>`, for example `eight-pod A1B2`. Two hubs with one name still differ |
| SRV | The API's port (8790), on the host `bedussi-<first 12 hex of the fingerprint>.local`. The hub's own name, never the Pod's `<hostname>.local` |
| A | The hub's IPv4 address on the LAN |
| TXT | `txtvers=1`, `name=<hub name>` (as `GET /v1/health` gives it), `fp=<first 16 hex of the fingerprint, lower case>`, `version=<hub version>`, `api=v1` |

How to use it:

- **A paired app** browses `_bedussi._tcp` and takes the instance whose `fp` its pinned fingerprint starts with. The address and port it resolves replace the stored ones, so the hub is found again after its address changed. The TLS pin is checked as always; a wrong hub fails there.
- **An unpaired app** lists what it finds by `name`. Pairing still needs the code from the QR, or the 6-digit code with the address filled in from discovery. The check shown when pairing by hand (`A1B2 C3D4`) comes from the certificate the hub presents, never from the TXT record.
- **Home Assistant** matches the type `_bedussi._tcp.local.` (zeroconf) and reads `name` and `fp`.
- From a Mac: `dns-sd -B _bedussi._tcp`, then `dns-sd -L "eight-pod A1B2" _bedussi._tcp`.

What the responder does:

- Announces three times, a second apart, when the hub starts and when its LAN address changes (checked every 30 s), and answers PTR, SRV, TXT and A questions for its names. A question that asks for a unicast answer gets one; a resolver that is not an mDNS responder (asking from another port than 5353) gets its id and question back, with TTLs of 10 s.
- TTLs: 120 s for SRV and A, 75 minutes for PTR and TXT. The hub sends no goodbye when it stops, so a browser can list a stopped hub until those run out; resolving it fails after 2 minutes.
- It is built into the hub and needs no avahi or other package. UDP 5353 is opened shared (`SO_REUSEADDR`, `SO_REUSEPORT`), so it runs next to a responder the system has.
- IPv4 only. No probing for name conflicts: the names carry the fingerprint.
- If the port cannot be opened or multicast is not allowed, the hub logs it once (`mdns: cannot listen …`), tries again every minute and runs on without discovery. A firewall that drops multicast (free-sleep's does, [proposals/free-sleep-migration.md](proposals/free-sleep-migration.md) C6) hides the hub from browsers; pairing by QR still works.
- `bedussi-hub serve --no-mdns` switches it off. A hub listening on loopback only is not advertised.

Not checked on a Pod yet: whether its firewall lets UDP 5353 and multicast through.

## Routes

| Route | Auth | Reply |
|---|---|---|
| `GET /v1/health` | no | `{"ok":true,"name":"eight-pod","version":"0.1.0","mode":"shadow"}` |
| `POST /v1/pair` | code | `code` is the long or the short code. `{"deviceId","token"}`; 403 bad, used, expired or voided code; 400 bad body or name (1–64 printable chars) |
| `GET /v1/state` | yes | The [state object](#state-object) |
| `GET /v1/events` | yes | SSE: `event: state` with the full state as `data`, on connect and after each change (at most 1/s); `: keepalive` every 15 s |
| `GET /v1/raw` | yes | The raw-data feed for a logger ("deep metrics mode"): every `rawmem.>` NATS message as `text/plain`, streamed until the client hangs up. First line `# bedussi-raw epoch=<e> oldest=<seq> next=<seq> gap=<0\|1>`, then one `<seq> <unix ms> <subject> <payload hex>` line per message, `: keepalive` after 15 s of silence, `# gap from=<seq> to=<seq>` if the reader fell behind. The hub keeps the last 10 minutes (at most 16 MiB) in memory; `?after=<seq>&epoch=<e>` resumes after the last stored record. `epoch` changes each time the hub starts; another epoch starts from the oldest kept. NATS itself stays on 127.0.0.1 |
| `POST /v1/commands` | yes | See [Commands](#commands) |
| `POST /v1/sounds?name=<name>` | yes | Adds a custom alarm tone. The body is the audio file itself (any `Content-Type`; MP3, M4A/AAC, ALAC, WAV, FLAC, Ogg, Opus, CAF), streamed, at most 25 MB. `name` is percent-encoded, 1–40 printable characters. The hub keeps the first 3 minutes as mono 44.1 kHz FLAC, levelled to about −20 dB mean (peaks at most −1 dB). `{"sound":{"id":"custom-1a2b3c4d","name","symbol":"music.note","custom":true}}`; it is listed in `speaker.alarmTones` at once. 400 bad name or no playable audio, 409 when 20 custom tones exist, 413 too large. Either mode |
| `PATCH /v1/sounds/<id>` | yes | Renames a custom tone: `{"name":"..."}`. The same reply as adding; 404 unknown id |
| `DELETE /v1/sounds/<id>` | yes | Deletes a custom tone. `{"ok":true}`; 404 unknown id. Alarms that play it ring `chimes` |
| `POST /v1/pairing-codes` | yes | `{"code","shortCode","expiresMs","url"}`: a QR URL for another phone, using the `Host` the caller connected to |
| `POST /v1/presence/calibrate` | yes | "Bed is empty, calibrate now". Body `{"side":"left"}`, `"right"` or `"both"` (empty body: both). Takes a baseline from each side's last 5 minutes, always accepted. The [presence object](#presence); 409 when a side has under 80 % of those 5 minutes with readings (nothing changes); 400 bad side |
| `POST /v1/sleep/verdicts` | yes | A sleep detector's verdicts ([Follow sleep](#follow-sleep)): `{"verdicts":[{"side":"left","state":"asleep","atMs":…,"sinceMs":…}],"detector":"still-15"}`, at most 8. `state` is `asleep` or `awake`; `atMs` is the time it applies to; `sinceMs` (optional) when the current sleep began. `{"accepted":n,"ignored":m}`: one more than 5 minutes old, or more than a minute ahead of the hub's clock, is ignored. 400 on anything else. The hub only notes them; a night follows them when its profile has `followSleep` on |
| `GET /v1/storage` | yes | `{"retentionDays":30,"stats":{"buckets","oldestMs","newestMs","fileBytes"},"flash":{...}}`: the hub's SQLite store (see Storage), and how worn its eMMC is: `flash` is `{"device","name","maker","made":"YYYY-MM","sizeBytes","lifeA","lifeB","preEol","wearStep","level","writtenBytes","uptimeSecs","writesPerDay"}` or null where no eMMC reports wear. `lifeA`/`lifeB` are the chip's gauges in 10% steps (1..10, 11 = past rated life), `preEol` its spare blocks (1 normal, 2 warning, 3 urgent), `wearStep` the worse gauge, `level` `good`, `aging` or `worn`; any of them null when not reported. Writes count since the hub booted; `writesPerDay` is null under an hour of uptime |
| `GET /v1/export` | yes | The whole SQLite database as a download (`application/vnd.sqlite3`, `bedussi-<unix s>.db`), a consistent copy made with `VACUUM INTO` |
| `POST /v1/presence/labels` | yes | `{"side":"left","state":"in"}` (`state` `in` or `out`, optional `atMs`, else now on the hub's clock, at most 30 days back). `{"label":{"id","side","state","atMs","device"}}`; 400 bad body or time. See [Presence labels](#presence-labels) |
| `GET /v1/presence/labels` | yes | `{"labels":[...]}`, newest first. `?limit=` (default 100, at most 1000), `?sinceMs=` |
| `GET /v1/presence/labels.txt` | yes | Every label as `text/plain`, oldest first, one `<unix secs> <side> <in\|out>` line each, for `presence-replay --labels` |
| `DELETE /v1/presence/labels/<id>` | yes | `{"removed":{...label}}`; 404 unknown id |
| `GET /v1/sessions` | yes | `{"sessions":[...]}`, newest first. `?side=left\|right\|bed`, `?from=` / `?to=` wake dates (`YYYY-MM-DD`, inclusive), `?fromMs=` (ends at or after) / `?toMs=` (starts before), `?limit=` (default 100, at most 1000), `?deleted=true` to include sessions deleted by hand. See [Sessions and metrics](#sessions-and-metrics) |
| `GET /v1/sessions/<id>` | yes | `{"session":{...},"windowSecs":10,"points":[...]}`: the session and its 10 s points from in to out time (at most 36 h); 404 unknown id |
| `PATCH /v1/sessions/<id>` | yes | A hand edit: any of `{"kind":"night"\|"nap","inMs":…,"outMs":…,"deleted":false}`. `{"session":{...}}`; 400 bad body or times, 404 unknown id, 409 when another session covers part of the new time or the session is deleted. See [Hand edits](#hand-edits) |
| `DELETE /v1/sessions/<id>` | yes | Marks the session deleted (it is kept, see [Hand edits](#hand-edits)). `{"session":{...}}`; 404 unknown id, 409 already deleted |
| `GET /v1/sessions/settings` | yes | The session settings, the bed-mode setting and the rebuild's status. See [Session settings](#session-settings) |
| `PUT /v1/sessions/settings` | yes | Changes them (only the fields sent). The same reply as `GET`; 400 bad settings (nothing changes) |
| `POST /v1/sessions/rebuild` | yes | Rebuilds the sessions of the last 30 days from the stored 10 s data, on its own thread. 202 with the same reply as `GET /v1/sessions/settings`; 409 when a rebuild is running. See [Rebuilds and hindsight](#rebuilds-and-hindsight) |
| `GET /v1/metrics` | yes | `{"uncalibrated":true,"windowSecs":10,"points":[...]}` for `?fromMs=&toMs=` (required, at most 36 h apart), `?side=left\|right` (default both) |
| `GET /v1/mqtt` | yes | Home Assistant over MQTT: the broker settings without the password, and the link's status. See [MQTT](#mqtt) |
| `PUT /v1/mqtt` | yes | Changes the broker settings (only the fields sent). The same reply as `GET`; 400 bad settings |
| `GET /v1/devices` | yes | `{"devices":[{"id","name","createdMs","lastSeenMs"}],"you":"<your id>"}` |
| `DELETE /v1/devices/<id>` | yes | `{"ok":true}`; 404 unknown id. The device's token stops working at once, and its open `/v1/events` and `/v1/raw` streams end |
| `POST /v1/imports/eight-sleep` | yes | `{"profileId":"<id>","nights":[...]}`, at most 60 nights. Stores each night under the profile, replacing the same day. `{"saved":n}`; 400 if the profile id or any night is bad (then none is stored). See Eight Sleep import |
| `GET /v1/imports/eight-sleep` | yes | `{"profiles":{"<id>":{"nights","first","last"}}}`, ids lower case, days as `YYYY-MM-DD` |
| `GET /v1/imports/eight-sleep/<profile id>` | yes | `{"nights":[...]}`, most recent first. `?limit=` (default 30, at most 400), `?before=YYYY-MM-DD` to page back |
| `DELETE /v1/imports/eight-sleep/<profile id>` | yes | `{"removed":n}` |
| `GET /v1/update` | yes | The [update status](#updates) |
| `PUT /v1/update/package` | yes | The release binary as the raw body, at most 48 MB. `{"size","sha256","receivedMs"}`; 400 not an aarch64 binary or cut short, 409 update in progress, 413 too large |
| `POST /v1/update/install` | yes | The release's `manifest.json` as the body. 202 `{"switching":true,"kind","from","to","deadlineMs"}`; see [Updates](#updates) for errors |
| `POST /v1/update/rollback` | yes | 202, same reply; 409 no previous version or update in progress |
| `POST /v1/update/channel` | yes | `{"channel":"stable"}` or `"nightly"`. The update status |
| `GET /v1/logs` | yes | The hub's recent log lines and how `frank` stands: `{"lines":[...],"journalError":null,"version","mode","startedMs","nowMs","frank":{"up","connected","heartbeatMs"}}`. `lines` are `journalctl -u bedussi-hub -o short-iso`, oldest first; `?lines=` (default 200, 1 to 2000). If the journal can't be read, `lines` is empty and `journalError` says why. `startedMs` is when this hub process started; compare `nowMs` with the phone's clock. 400 `lines` not a number |
| `POST /v1/restart` | yes | Restarts the hub program about 2 s after the reply: 202 `{"restarting":true,"inSeconds":2}`. Only `bedussi-hub.service` restarts; `frank` keeps the bed at its last setting until the hub is back, about 10 s later. 409 while an update switches |

Other methods on these paths give 405; other paths 404. Errors are
`{"error":"<text>"}`. Request bodies are at most 512 KB, except the update
package.

### Eight Sleep import

Nights the app read from Eight Sleep's cloud (`docs/IMPORT.md`), kept apart
from the hub's own metrics in `DIR/imports/eight-sleep/<profile id>/<day>.json`.
An Eight Sleep login is one person, so nights belong to a profile; `side`
only records where a night was slept, when Eight Sleep says. Profile ids are
matched in any case and may hold only letters, digits and `-` (at most 64).
The hub never contacts Eight Sleep. A night:

```json
{"day":"2026-12-07","side":"left","sessionId":"…","timeZone":"Europe/London",
 "presenceStartMs":1796705760000,"presenceEndMs":1796744310000,
 "sleepStartMs":…,"sleepEndMs":…,
 "presenceSeconds":38550,"sleepSeconds":30270,"deepSeconds":5850,"remSeconds":8160,
 "lightSeconds":16260,"awakeSeconds":2730,"wasoSeconds":960,"score":93,
 "heartRate":70,"hrv":42.5,"breathingRate":13.2,"tossAndTurns":36,"snoreSeconds":300,
 "stages":[{"stage":"awake","seconds":1410},{"stage":"light","seconds":300}],
 "series":{"heartRate":[[1796707200000,82]],"hrv":[...],"breathingRate":[...],"bedTempC":[...],"roomTempC":[...]}}
```

`day`, `presenceStartMs` and `presenceEndMs` are required; the rest
may be left out. Unknown fields are refused. Series are `[unix ms, value]`,
at most 4000 points each.

## Updates

PRD 5.13. The app finds a release, downloads it and hands it to the hub; the hub checks the signature, switches, and goes back to the previous version by itself if the new one does not come up. The hub never goes online. Release format, channels and the hub side: [RELEASES.md](RELEASES.md).

### Update status

`GET /v1/update`:

```json
{
  "version": "0.2.0",
  "channel": "stable",
  "target": "aarch64-unknown-linux-musl",
  "previous": "0.1.0",
  "package": {"size": 4784360, "sha256": "<hex>", "receivedMs": 1765300000000},
  "pending": {"kind": "install", "from": "0.1.0", "to": "0.2.0", "startedMs": 0, "deadlineMs": 0},
  "last": {"result": "installed", "kind": "install", "from": "0.1.0", "to": "0.2.0", "atMs": 0},
  "keyIds": ["6baf337a0aa36179"]
}
```

| Field | Meaning |
|---|---|
| `version` | What runs now (also in `/v1/health`) |
| `channel` | `stable` (default) or `nightly`. Shared by every phone |
| `previous` | The version a rollback would go to; null if none is kept |
| `package` | An uploaded binary not installed yet; null if none |
| `pending` | A switch in progress (null otherwise). It ends by `deadlineMs` (90 s after the start) |
| `last` | How the last switch ended: `result` `installed` or `rolledBack` (with `reason`), `kind` `install` or `rollback`; null before the first |
| `keyIds` | Signing keys this hub trusts |

### Finding a release

Releases are on GitHub, public, no token needed. The API allows 60 unauthenticated requests an hour per address; check at most a few times a day.

- **stable:** `GET https://api.github.com/repos/jasoncronje/bedussi/releases/latest`, or straight to the manifest: `https://github.com/jasoncronje/bedussi/releases/latest/download/manifest.json`.
- **nightly:** `GET https://api.github.com/repos/jasoncronje/bedussi/releases?per_page=30` and take the newest by version among releases tagged `v<stable>` or `v<x.y.z>-nightly.<...>`, skipping drafts. A nightly hub also takes a stable that is newer.

Each release has two assets: `manifest.json` and the binary named by its `file`; download both from their `browser_download_url`. Compare versions in semver order (RELEASES.md), never as strings.

### Installing

1. Download `manifest.json`. Offer the update only if its `version` is newer than the hub's and `minAppVersion` is at most the app's `CFBundleShortVersionString`. The app may check the signature itself (the signed lines are in RELEASES.md); the hub always does.
2. Show `notes`. Nothing installs without the user's OK.
3. Download the binary and check its `size` and `sha256` against the manifest.
4. `PUT /v1/update/package` with the bytes as the body (`Content-Type: application/octet-stream`, `Content-Length` required). Check the reply's `sha256`.
5. `POST /v1/update/install` with the manifest exactly as downloaded. 202 means the switch has started. Errors: 400 bad manifest; 403 bad signature or unknown key; 409 no package uploaded or it does not match the manifest, another update in progress, or a nightly on a stable hub (set the channel first).
6. About 2 s later the hub restarts and drops connections. Reconnect (same address, certificate and token) and poll `GET /v1/update` every few seconds until `pending` is null, for up to 2 minutes. Then `last.to` is the new version and `last.result` says `installed` or `rolledBack` (show `reason`).

`POST /v1/update/rollback` goes back to `previous` the same way, with the same 202 and the same polling.

While the hub restarts, the bed keeps its last setting.

## Commands

`POST /v1/commands` with one JSON command. `zone` is `left`, `right` or `both`. Levels are -100..100 (the app's −10..+10 × 10).

### Direct control

Control mode only; 409 in shadow mode, except the commands marked **Either mode**.

| Command | frank | Notes |
|---|---|---|
| `{"type":"setLevel","zone":"left","level":-20}` | `11` / `12` level | Clamped to the hub's `limits`. Does not switch the side on. Ends Cool fast there. |
| `{"type":"setPower","zone":"both","isOn":true}` | `11` / `12` level, `9` / `10` seconds, `16 empty` during vibration | For a running `both` profile, either side controls both. On sets 12 hours. A side that was off starts at the bedtime level of its profile (0 without a profile). Off sets 0 seconds. Both commands end Cool fast. See [Schedules](#schedules) for alarm behavior. |
| `{"type":"prime"}` | `13` | Starts priming. Not yet tried on hardware. |
| `{"type":"stopAlarm"}` | `16 empty` | Stops a ringing alarm on both sides (vibration and sound), and cancels snoozes. The sides a profile's alarm rang on turn off ([Schedules](#schedules)). |
| `{"type":"stopAlarm","alarmId":"<id>"}` | `16 empty` | Stops one alarm wherever it rings (vibration and sound) and cancels its snooze. frank's stop has no side, so another alarm vibrating meanwhile rings again at once for the rest of its time. Sends frank nothing when that alarm is not ringing; 200 either way. Ids match in any case. Its sides turn off ([Schedules](#schedules)). |
| `{"type":"snoozeAlarm","alarmId":"<id>","minutes":9}` | `16 empty` | Stops a ringing alarm and rings it again after `minutes` (1–30, clamped; default 9). `alarms` in the state shows `snoozedUntilMs`. Nothing if it is not ringing. A snooze is not the end of the alarm, so the Base does not go flat. |
| `{"type":"previewAlarm","zone":"left","vibrates":true,"vibrationIntensity":50,"vibrationPattern":"rise","soundID":"chimes","soundVolume":60,"seconds":10}` | `5` / `6` | The alarm editor's play button: rings an alarm's vibration and sound on the zone's sides for `seconds` (3–180, clamped; default 10), then stops by itself (frank's `du` is `seconds`; the sound rises over 2 s). The app sends it again before it runs out to play on, and `{"type":"stopAlarm","alarmId":"preview"}` ends it (nothing happens if none plays). Fields as in an alarm, each optional: `vibrates` true, intensity 50 (clamped 1–100), pattern `rise` (unknown → `rise`), no sound, `soundVolume` the speaker volume. Replaces a preview in progress; `stopAlarm` (with or without `"alarmId":"preview"`) or a stop tap ends it sooner. Not listed in `alarms` or `alarmRingingUntilMs`. The vibration and sound start within a second (the scheduler sends them). 409 while a real alarm rings; 400 when it would neither vibrate nor sound. |
| `{"type":"moveBase","head":10,"feet":0}` | — | **Either mode.** Moves the Base, in the Eight Sleep app's units (head 0–45, feet 0–20; clamped). The hub writes to the Base through BlueZ while Capybara keeps the Bluetooth link ([PROTOCOLS.md](PROTOCOLS.md) §3). 502 when the Base is not connected or refuses. `base` in the state follows it. |
| `{"type":"setVolume","volume":40}` | — | **Either mode.** Speaker volume 0–100 (clamped), 1:1 with the hub's PulseAudio stream volume as Eight Sleep's player does it. Applies at once to what is playing. Saved across restarts. |
| `{"type":"playSound","id":"ocean","minutes":30}` | — | **Either mode.** Plays a soundscape from `speaker.soundscapes` on the Base speaker (A2DP, [PROTOCOLS.md](PROTOCOLS.md) §4), fading in over 3 s. `minutes` (1–720) is the sleep timer: it fades out over the last 10 s and stops; without it, plays until `stopSound`. Replaces what was playing. Connects the Base speaker first if it is not connected (after a reboot nothing else does). 400 unknown `id` or bad `minutes`; 502 if the speaker does not connect within ~15 s or ffmpeg or pacat cannot start. Resumes after a hub restart while its timer has time left. Played over a ringing alarm, it replaces the alarm's sound. |
| `{"type":"stopSound"}` | — | **Either mode.** Stops playback, an alarm's sound included. A profile's bedtime sound stopped this way stays off for that night ([Schedules](#schedules), Sound at bedtime). |
| `{"type":"setEndel","enabled":true}` | — | **Either mode. Experimental.** Lists Endel's Sleep (`endel-sleep`) and Rainy Outside (`endel-rain`) soundscapes in `speaker.soundscapes` and lets `playSound` play it, streamed from Endel's web player ([ENDEL.md](ENDEL.md)). Saved; off by default. Off stops it if it plays. `speaker.endel` shows the setting. A `playSound` of it returns 502 when Endel can't be reached. Never an alarm's sound (it rings `chimes`). |
| `{"type":"setLedBrightness","level":30}` | `8` settings | Hub light, 0–100. Resends frank's last reported settings map with `lb` changed; 502 until frank has reported one. `frank.ledBrightness` in the state shows the value. The hub saves the level (`led-brightness`) and sets it again when frank reports a different one after it connects, since frank comes back at 100 after a reboot. |
| `{"type":"coolFast","zone":"left","minutes":10}` | level, duration | Sets the coldest allowed level for 1–240 minutes. The controller countdown covers only that interval. See [Schedules](#schedules) for the temperature after cooling. |
| `{"type":"startNap","profileId":"<id>","minutes":20}` | level, duration | Starts a nap for 1 to 240 minutes. A side that was off starts at the bedtime level. A new nap replaces the previous timer or alarm for that profile. The hub returns 404 for an unknown profile and 400 for a paused or Away profile. |

### Schedule

Stored in either mode; run only in control mode.

| Command | Notes |
|---|---|
| `{"type":"setTimeZone","timeZone":"Europe/London"}` | IANA name; 400 if unknown. Nothing is scheduled until it is set. `NetworkHub` sets the phone's zone when the hub has none. |
| `{"type":"saveProfile","profile":{...}}` | BedussiKit's `Profile` JSON, dates as Unix ms. The hub matches `id` in any case. Edits require the [original revision](#profile-revisions). Levels and minutes are clamped; name 1–64 characters; at most 8 profiles and 16 alarms each. Fields the hub does not use are stored and returned as sent. The hub keeps the profile audio fields for compatibility. Only routines schedule bedtime sounds. Alarm `soundID` (optional) is the sound it plays and `soundVolume` (optional, 0–100, clamped when it rings) its volume ([Schedules](#schedules), Sound). The profile controls `base.flatAfterAlarm`. Only routines schedule bedtime moves. `taps` is the profile's tap gestures, each action clamped ([Tap gestures](#tap-gestures)); left out, the profile keeps its own, or a new one gets the defaults. `routines` is the profile's bedtime routines ([Schedules](#schedules), Bedtime routines), at most 16; left out, the profile keeps its own. Alarm `vibrationIntensity` is clamped to 1–100 and an unknown `vibrationPattern` becomes `rise`. `isPaused` is the app's: sending `false` resumes a profile, `true` pauses it. **At most one active profile per side** ([Profile conflicts](#profile-conflicts)): 409 when the profile would be active on a side another active profile has, with an error naming that profile. **One profile per name** ([Profile names](#profile-names)): 409 for a new profile, or a rename, onto another profile's name. |
| `{"type":"claimProfile","profile":{...},"conflicts":[{"id":"<id>","revision":"<revision>"}]}` | The hub activates the target and pauses all listed owners in one save. See [Profile conflicts](#profile-conflicts). |
| `{"type":"deleteProfile","id":"<id>"}` | 404 unknown id. |
| `{"type":"savePreset","preset":{"id":"<id>","name":"TV","head":30,"feet":10,"symbol":"tv"}}` | BedussiKit's `BasePreset`. Adds or replaces by `id` (any case). The bed's presets are shared by every profile. Head and feet are clamped to the Base's limits (45, 20); name 1–64 characters; at most 16 presets; `symbol` is optional; other fields are kept. **Either mode.** |
| `{"type":"deletePreset","id":"<id>"}` | 404 unknown id. A profile whose bedtime preset is gone no longer moves the Base at bedtime. **Either mode.** |
| `{"type":"cancelNap","profileId":"<id>"}` | Cancels the timer and any ringing or snoozed nap alarm for that profile. The controller keeps its current temperature and duration. |
| `{"type":"setDailyPrime","enabled":true,"time":{"minutes":840}}` | Daily prime, hub-wide. `time` is minutes after local midnight (BedussiKit's `TimeOfDay`). Off by default, 14:00. See [Daily prime](#daily-prime). |
| `{"type":"setNightStart","mode":"on"}` | Night start, hub-wide: `shadow` (default) only logs when a night would start early; `on` starts it. See [Night start](#night-start). |
| `{"type":"setTapAction","zone":"left","gesture":"triple","action":{"type":"warmer","steps":1}}` | What a tap gesture does on a side no unpaused profile has (`both` sets both). A profile's own `taps` win. `gesture`: `double`, `triple`, `quad`. No `action` (or `null`) clears it. See [Tap gestures](#tap-gestures). |

### Replies

| Reply | When |
|---|---|
| 200 `{"ok":true}` | Stored, or frank acknowledged every frame. The next state event shows the change. |
| 409 | A direct-control command in shadow mode |
| 400 | Malformed command, bad profile or time zone |
| 404 | Unknown profile |
| 409 | A profile revision, owner list, side assignment or name conflicts with the current profiles. See [Profile revisions](#profile-revisions), [Profile conflicts](#profile-conflicts) and [Profile names](#profile-names). |
| 501 | A `type` the hub does not handle yet |
| 502 | frank not connected, or it refused a frame |
| 504 | No answer from frank within 10 s |

## Profile revisions

A revision identifies the profile that the user opened. The hub includes a `revision` string for each profile in `GET /v1/state` and state events.

1. For a new profile, omit `revision`.
2. For edits, send the original `profile.revision` with `saveProfile` or `claimProfile`.
3. If the hub returns 409, reload the profiles before the user reapplies the edit.

The hub rejects a missing or stale revision for an existing profile. It also rejects an edit to a deleted profile. A one-time alarm changes the revision when it fires. Older apps that discard the revision need an update to edit profiles.

The hub writes the schedule before it applies a profile save, switch or deletion. If the write fails, the previous schedule stays active.

## Profile conflicts

A side has at most one **active** profile. Active means not paused; Away is temporary and does not free the side.

- A `both` profile conflicts with any other active profile. Two active `left` (or two active `right`) profiles conflict. `left` and `right` don't.
- `saveProfile` refuses (409) a new profile, a resume (`isPaused` false after true) or a zone change that would conflict. The error names the other profile, for example `Sam is already on the right side. Pause Sam first, or pick another side for Alex.` The hub keeps the current profiles.
- For a switch, send `claimProfile` with the full target profile and each owner that the user agreed to pause. Include the original `id` and `revision` of each owner exactly once. If the list or any revision differs from the current state, the hub returns 409. A rejected switch keeps every owner active.
- The hub never pauses or resumes a profile by itself, and deleting a profile resumes nobody.
- A hub may already hold a conflict (stored by an older version). It keeps it and runs both profiles as before; saving either one with the same zone and paused state still works. `profileConflicts` in the state lists each pair: `[{"profileIds": ["<id>", "<id>"], "zone": "left"}]`, where `zone` is the side they share (`both` for two `both` profiles). It is empty normally.

## Profile names

No two profiles share a name, compared trimmed and in any case (`Alex`, ` alex ` and `ALEX` are one name).

- `saveProfile` refuses (409) a new profile, or a rename, onto a name another profile (another `id`) has: `There's already a profile called Alex. Pick another name.` Nothing is stored. Saving a profile under its own `id` with its own name (or the same name in another case) works.
- A hub may already hold two profiles with one name (stored by an older version). It keeps them and runs them as before, and each can be saved with its name unchanged; only a new duplicate is refused. `profileNameClashes` in the state lists them: `[{"name": "Alex", "profileIds": ["<id>", "<id>"]}]`, `name` as the first one has it. It is empty normally; the app can ask for one to be renamed.
- The free-sleep import gives two sides with one name two names, the second with ` 2` (`Alex`, `Alex 2`), and says so in its notes.

## Schedules

A profile runs when it is neither paused nor Away. For a running `both` profile, either side targets both for `setPower`, `setLevel`, `coolFast` and temperature taps. A tap uses the target on the side that received it. Each side keeps its own countdown. Without that profile, the requested zone applies. Presence `bedMode` (`auto` or `oneSleeper`) does not change command routing.

Manual Off cancels the nap and skips the wake on both sides after both controllers accept it. Manual On restores upcoming alarms on both sides. If only one side accepts Off, the other keeps its alarm and the phone receives no skip for that occurrence.

Phones use `skippedAlarms` to cancel a specific occurrence after manual Off. Two alarms can share a time, so clients match both the profile ID and the alarm ID.

For a one-time alarm, `nextWeekMs` is null. For a repeat, it gives the next occurrence on the same weekday. The hub removes the entry when the wake passes or manual On restores it.

Phones use the hub’s `timeZone` for alarms and the phone clock if the zone is missing or unknown. Android schedules each weekday and skips occurrences through `fireMs`. iOS schedules `nextWeekMs` and later dates as space permits. After the skipped wake, the next sync restores the repeat. Both platforms keep other weekdays and absolute snooze deadlines.

Older hubs omit `skippedAlarms`. A phone needs a state update from a compatible hub before the wake to cancel an existing local alert.

In control mode the hub runs each unpaused profile's night once a second, the way BedussiKit's `SimulatedHub` does (`crates/bedussi-hub/src/schedule.rs`):

- A night starts `leadMinutes` before bedtime. If an alarm rings within 16 hours of bedtime, the night ends `offAfterAlarmMinutes` after that alarm. Otherwise, the hub uses `fallbackMinutes`.
- Night starts `nightAfterMinutes` after bedtime. Dawn starts `dawnAfterMinutes` after Night. Each new phase restores its scheduled temperature even when two phases use the same level. A manual temperature change holds within the current phase across a hub process restart.
- Manual Off takes effect on each side that frank accepts. It stops active alarms, cancels snoozes and blocks later phases and the bedtime Base move for that night. An unaffected partner keeps their alarm.
- Off skips existing alarms and their warm-ups for 12 hours or until the current night ends, whichever comes later. The next scheduled night ends this protection at its start. The hub remembers skips across restarts. New alarms can ring. Manual On restores upcoming alarms and resumes any remaining warm-up.
- Cool fast and naps use separate timers, even without a time zone. If the hub stops, the controller ends cooling at its deadline.
- When Cool fast ends, the hub resumes any active alarm warm-up or scheduled night on that side. Otherwise, it restores the previous temperature for the rest of an active nap. If the previous temperature is unknown, it uses the bedtime level. With no active timer, it switches the side off.
- Away stops cooling on the next tick. A manual temperature change ends cooling and restores the remaining nap or night countdown.
- An alarm with `thermalWakeMinutes` sets `thermalWakeLevel` that long before it rings. Dawn leaves the temperature on that side alone through the tick that starts the alarm. Without an active night or nap, the controller timer ends at the alarm time plus `offAfterAlarmMinutes`. A late start or retry uses the time left. See [the Saturday alarm example](EDGE-CASES.md#saturday-alarm).
- When a one-time alarm fires, the hub disables it. The hub keeps the original shutoff time for that night across restarts. The next night uses its own schedule.
- A nap timer works without a time zone. Manual Off cancels the nap on that side. When the nap ends, the hub turns off each remaining side unless another schedule or command controls it.
- The nap alarm uses rising vibration at intensity 50 and plays `chimes` on the speaker. The hub can recover it after a restart for the rest of its 30-minute window. Use the nap ID from `alarms` for `stopAlarm` and `snoozeAlarm`. A scheduled alarm can ring independently on the same side.
- **Vibration.** An alarm with `vibrates` sends frank `5` / `6` (left / right) when it rings: hex CBOR `{"pl": vibrationIntensity, "du": 180, "pi": vibrationPattern, "tt": ring time in Unix seconds}`. Each command vibrates for 3 minutes; while the alarm rings the hub sends another as each runs out (a `rise` pattern carries on as `double`), until `stopAlarm`, a stop or snooze tap, or 30 minutes after it started. A vibration frank misses is retried for 2 minutes. Proven on the Pod on 2026-12-09 (left side, `pl` 50, `du` 10, `double`). A double tap stops it on that side inside frank, and the hub then snoozes or stops it everywhere ([Tap gestures](#tap-gestures)).
- **Sound.** An alarm with `soundID` (a `speaker.alarmTones` or `speaker.soundscapes` id; absent is silent) plays it on the Base speaker while it rings (until stopped, at most 30 minutes), rising from silence over 30 s to the alarm's `soundVolume`, or to the speaker `volume` without one. The alarm's own volume leaves the speaker `volume` (sleep sounds) alone, and `setVolume` while it rings sets the speaker volume without changing the alarm's. The alarm tones (Android's Material alarm sounds, Apache 2.0) and `chimes` are made for this; a tone is a recording of 9–40 s, looped. An id the hub does not know, or a tone whose file is missing from `<dir>/sounds` (the hub writes them there from its binary at start), plays `chimes`. It stops with `stopAlarm`, `stopSound`, a stop or snooze tap, or when the 30 minutes end, and plays again when a snooze rings again. A soundscape that was playing pauses and comes back afterwards while its sleep timer has time left. `speaker.playingId` shows the alarm's sound meanwhile. An alarm with a sound and without `vibrates` rings with sound only; one with neither does not ring. If the speaker does not connect, the hub tries again every 10 s while the alarm rings. After a hub restart an alarm still ringing sounds again (from the start), and the soundscape it interrupted waits until it ends.
- Away skips scheduled warm-ups and ends active nights. On its next tick, the hub stops standalone heat that still belongs to that profile. A later manual command takes priority.
- **Bedtime routines.** A profile's `routines` set its nights by the day of the week. Each is `{"id": "<id>", "name": "Weekend", "weekdays": [6, 7], "isEnabled": true, "bedtime": {"minutes": 1410}, "bedtimeLevel": -30, "basePresetID": "<preset id>", "audio": {"soundID": "<speaker.soundscapes id>", "minutes": 45}}`. `weekdays` (1 is Sunday) are the evenings its nights begin; a `bedtime` before noon falls on the next morning (Friday at 00:30 is Saturday 00:30). Only enabled routines start a night. When the hub loads a stored profile without `routines`, it converts the old bedtime to a daily routine. An explicit empty list disables scheduled nights. New profiles start with an empty list unless the client supplies routines. Without a matching routine, the hub skips bedtime temperature, elevation and audio. A routine can override the profile bedtime temperature with `bedtimeLevel`. Night and Dawn use the profile levels. The routine sets the optional `basePresetID` and `audio`. Two enabled routines on one day: the first in the list wins. A side switched on by hand starts at the Bedtime level of the night running, else of the next one.
- **Base at bedtime.** At bedtime, the Base moves to the preset in the active routine if the profile runs. The Base is shared, so the last bedtime wins; two in the same second resolve to the later bedtime. Nothing moves if the preset is gone.
- **Sound at bedtime.** If the profile runs, the hub plays the sound from the active routine on the Base speaker as `playSound` does (at the speaker `volume`, fading in), until `audio.minutes` after bedtime (1–720, clamped; 30 without one), then it fades out and stops. `speaker.playingId` and `speaker.stopsAtMs` show it. A night that starts early ([Night start](#night-start), `on`) plays it at the real start instead, for `minutes` from then. Control mode only: in shadow mode nothing plays. Rules:
  - **The side must be on.** It plays only if one of the profile's sides is on at that moment (bedtime switching it on counts). A side switched off by hand before bedtime stays quiet.
  - **Once a night.** After it was stopped (`stopSound`) or ran out, nothing brings it back that night: not a second early start after a cancelled one, not the clock's bedtime, not a restart.
  - **Your own sound wins.** If a sound started with `playSound` plays (or waits to resume after a restart), it is left alone and the bedtime sound is skipped for the night. One speaker is shared: a later bedtime's sound replaces an earlier bedtime's.
  - **Not while an alarm rings.** It waits for a ringing alarm or preview (vibration or sound, either side) to end and then plays for what is left of its time, or not at all if that ran out. An alarm with a sound that rings later interrupts it like any soundscape, and it comes back afterwards while its time lasts.
  - **Restarts.** A hub restart mid-sound resumes it for the rest of its time (`speaker.json`), and never past it. A bedtime that passed while the hub was down (up to 30 minutes) plays for what is left. The bedtimes asked for are kept in `schedule-runtime.json`.
  - A `soundID` the hub does not know (a deleted tone, Endel switched off) plays nothing. If the speaker does not connect, the hub tries again every 30 s, up to 10 times.
- **Off after a stop.** A profile's alarm stopped (not snoozed) by `stopAlarm` or a stop tap, also while it is snoozed, turns off every side it rang on within a second, as a manual Off: the night ends there, and the profile's other alarms within 12 hours are skipped. An alarm that rings out after 30 minutes leaves the night to end `offAfterAlarmMinutes` after it. Naps and previews do not turn anything off.
- **Flat after the alarm.** When an alarm of a profile with `base.flatAfterAlarm` is over (it rang out after 30 minutes, a tap stopped it, or `stopAlarm`), the Base goes flat (0, 0). A snooze is not the end; the stop after it is. A failed Base move is logged, not retried. Bedtimes skipped by a restart or a clock jump, and alarms skipped by a clock jump, do not move the Base later.
- **Restarts.** The night's progress is kept in `schedule-runtime.json` ([notes/crash-recovery.md](notes/crash-recovery.md)). After a restart of the program in the same night it sends frank nothing new, so a manual change holds; after a Pod reboot it applies the current phase again. Cool fast, alarms ringing and snoozes carry on; an alarm due while the hub was down rings late, for what is left of its 30 minutes. If frank misses a command, the hub retries every 10 s. The hub also checks that frank still has what the schedule applied: if frank reports a side off, or on at another target level, for 20 s (it comes back with both sides off after a reboot or a restart of its own), the level and the rest of the duration are sent again, at most 3 times per applied level. A side changed by hand is not checked until the next phase, and a side the schedule left off is never switched on. Nothing in `/v1/state` changes for this; resends are in the hub's log.
- Schedules run only while the [clock](#clock) is trusted.

### Clock

The Pod 4 hub has an RTC that sets the clock at boot, and `systemd-timesyncd`, which creates `/run/systemd/timesync/synchronized` once it syncs (checked read-only on 2026-12-09). If the RTC has lost its time, the hub can boot at an old date until NTP answers.

Each second the hub decides whether to trust the clock (`crates/bedussi-hub/src/clock.rs`). The first match wins:

| Check | `clock.reason` | Trusted |
|---|---|---|
| Before 2026-12-01 UTC (a build floor) | `beforeBuild` | no |
| timesyncd has synced since boot | `ntp` | yes |
| Before the time saved in `DIR/clock` (saved hourly while synced) | `beforeLastSeen` | no |
| Less than 5 minutes since the Pod booted (not since the hub program started) | `waitingForNtp` | no |
| Otherwise: the RTC's time, unconfirmed | `unsynced` | yes |

While the clock is not trusted, nothing scheduled runs: no phases, warm-ups, alarms, nap or Cool fast endings, or snoozes. The hub sends frank nothing, so a side that is on stays as it is and frank switches it off when the duration it last got runs out. Commands from the app still work. The time that passes is not replayed once the clock is trusted: the hub applies the current phase. The one exception is an alarm due while the program was down or restarting (a reboot waits for NTP): it rings late at the first trusted tick, within its 30 minutes.

**Clock jumps.** The wall clock is compared with a monotonic clock every second. A difference of 2 s or more is a jump (NTP stepping, or someone setting the time), either way, trusted or not. Cool fast, naps, snoozes and vibrations in progress move with the clock and keep their real length; the scheduler carries on from the new time without treating the jump as a gap. So a jump forward does not ring the alarms it skips, a jump back rings an alarm again at the real time only if it first rang early on a fast clock, and the night's phase becomes the one for the new time.

A clock that is wrong but later than the saved time and never corrected by NTP cannot be detected.

## Tap gestures

Control mode only. frank's status has three counters, `doubleTap`, `tripleTap` and `quadTap`, each `{"l":n,"r":n}` (`crates/bedussi-hub/src/taps.rs`).

During an alarm frank handles a double tap itself: it stops that side's vibration and counts it in `dismissAlarm` (`{"l":n,"r":n}`) instead of `doubleTap` (Pod 4, 2026-12-14; the counter is unconfirmed). A rise there is a gesture on that side: a triple or quad counted on that side in the same reading makes it that gesture, else it is a double tap. The hub runs the gesture's `ringing` action on every side the alarm rings and logs `frank dismissed the alarm on the left side (Double tap)`. Whether frank also dismisses on a triple tap, and which counters move then, is unconfirmed.

Each poll (1 s) the hub compares them with the last reading: a counter that went up is one gesture on that side, however much it rose. A counter seen for the first time, lower than before (frank restarted), missing, or read after frank reconnects is a new baseline, not a tap. The action runs within about a second.

**Whose taps.** Each profile has its own, in the profile's `taps` (`{"double": action|null, "triple": ..., "quad": ..., "ringing": {"double": ..., "triple": ..., "quad": ...}}`), saved with `saveProfile`. A tap on a side runs the action of that side's unpaused profile, so switching profiles switches the taps. A side no unpaused profile has uses the bed's settings (`taps` in the state, set with `setTapAction`). A new profile gets the defaults below. A `saveProfile` without `taps` keeps the profile's (an app from before per-profile taps). Profiles stored before per-profile taps take their side's bed settings when the hub starts.

Actions:

| Action | Does |
|---|---|
| `{"type":"warmer","steps":1}` | Set point up by `steps` × 10 levels (1–10 steps), clamped to `limits`. Like `setLevel`: does not switch the side on, ends Cool fast, holds until the night's next phase. Nothing if frank has not reported a set point or it is already at the limit. |
| `{"type":"cooler","steps":1}` | The same, down. |
| `{"type":"stopAlarm"}` | Stops the alarm ringing on this side, vibration and sound (frank `16`). Nothing if none rings there. |
| `{"type":"snoozeAlarm","minutes":9}` | Stops it and rings it again after `minutes` (1–30). Nothing if none rings there. |

By default a double tap is `cooler` 1 and a triple tap `warmer` 1; quad does nothing.

**While an alarm rings** on the side, `ringing` decides instead: `stopAlarm`, `snoozeAlarm` or `null` per gesture (any other action is stored as `null`). By default a double tap snoozes for 9 minutes and a triple tap stops; quad is `null`. A `null` falls back to the gesture's usual action if that is a stop or snooze, else the tap does nothing: no tap changes the temperature mid-alarm. A stop turns the bed off ([Off after a stop](#schedules)); a snooze leaves it on. `taps` without `ringing` (an older app or hub) gets the defaults. Taps stored with the old defaults (double `stopAlarm`, triple and quad nothing) take the new defaults when the hub starts; anything else set by hand is kept.

frank's stop has no side, so stopping one person's alarm would also stop the partner's: the hub rings the partner's again at once for the rest of its time. An alarm on a `both` profile stops on both sides. Tap actions are stored in `schedule.json` and kept in shadow mode, where Eight Sleep's software handles taps.

> [!WARNING]
> Unverified on the Pod: that a tap moves the counters, and whether a tap also stops frank's own vibration. Until checked on the bed, treat this as untested hardware behaviour. The checks are listed in [TAPS.md](TAPS.md).

## Daily prime

In control mode, with `dailyPrime.enabled` and a time zone set, the hub sends frank `13` (prime) once a day at `dailyPrime.time` in the bed's time zone (`crates/bedussi-hub/src/schedule/prime.rs`). In shadow mode Eight Sleep's software primes.

- **Window.** It may start from the set time until 30 minutes after, once per local date. A hub that restarts inside the window primes then; one that restarts later waits for tomorrow. A window that starts before midnight counts for the day it started.
- **Setting it.** A time already more than a minute past today waits for tomorrow; the current minute primes now. Changing the time re-arms a day that has not primed yet; a day that primed does not prime again.
- **DST.** A time inside the spring-forward gap primes just after it (02:30 → 03:30); a time that happens twice primes at the first.
- The hub skips the day if priming is in progress, the tank is empty or a side is on. A command that turns on a side in the same tick also blocks priming.
- Cool fast, naps, scheduled nights, alarm warm-ups and ringing or snoozed alarms block priming. The hub also skips priming within an hour of a scheduled night, warm-up or alarm with sound or vibration. It ignores alarms that manual Off skips on every affected side.
- An occupied side blocks the daily prime. The hub uses readings from both sides up to 60 seconds old. With missing, stale or future readings, it uses the other rules. The hub records the reason for each skip.
- **Failures.** If frank does not take the command, it is tried again every 5 minutes while the window is open.
- **Clock.** Nothing primes while the [clock](#clock) is not trusted; a window that passes meanwhile is not made up.
- **Differences from free-sleep.** The hub does not reboot before priming. Recalibrating presence after a prime (free-sleep does it per side) is not built yet.

Open items are in [Daily prime notes](notes/daily-prime.md).

## Night start

The hub watches each running profile in the 3 hours before its bedtime and starts the night early when the sleeper is in bed for it: turned on by hand and in bed, or 10 minutes in bed ([NIGHT-START.md](NIGHT-START.md)). `nightStart.mode` in the state says what it does:

- **`shadow`** (default): logs only (`night start (shadow): …` in the hub's log and `night-start.jsonl`).
- **`on`**: the night starts then. Bedtime's level applies at once, the Base moves to the bedtime preset, the profile's bedtime sound plays ([Schedules](#schedules), Sound at bedtime), and Night and Dawn count from the start instead of the scheduled bedtime. Alarms and the night's end don't move. More than 30 minutes out of bed before bedtime cancels it: the night goes back to the clock and the side stays as it is until then. Switching back to `shadow` does the same for a night already started.

`nightStart.earlyStarts` lists the nights started early (`profileId`, `bedtimeMs` it replaced, `startMs`, `reason`: `turnedOn` or `inBed`); each stays 24 h after its bedtime. They are stored, so a restart keeps the night as started.

## Follow sleep

Every profile starts Night when its sleeper falls asleep and Dawn `dawnAfterMinutes` after that, not by the clock. There is no switch; a `night.followSleep` from an older app is dropped ([AUTOPILOT.md](AUTOPILOT.md)). The levels are the profile's own. The hub does not detect sleep: a helper on the home network (the data logger) posts verdicts to `POST /v1/sleep/verdicts` about every 30 s, and the hub checks them:

- A verdict older than 5 minutes is silence.
- `asleep` counts only while the hub's own presence has the profile in bed.
- Phases only move forward: Bedtime, Night, Dawn.

Night starts at the first of these that applies:

1. **`sleep`:** a fresh `asleep` while in bed.
2. **`inBed`:** silence, and 45 minutes in bed. A fresh `awake` is not silence: Bedtime holds for as long as it takes. An empty bed holds Bedtime too.
3. **`clock`:** silence and presence unknown: `nightAfterMinutes` after bedtime.

Dawn starts `dawnAfterMinutes` after the sleep onset (`sinceMs`, at most 30 minutes before the verdict), after Night's start for `inBed`, and at the clock's own time for `clock`. A wake of 10 minutes or more (a fresh `awake`, or out of bed) holds Dawn back by its length, by at most 60 minutes a night; a wake never changes the level at that moment. Alarms, their warm-up, naps, Away and Cool fast run as before.

`followSleep` in the state lists tonight for each running profile: `profileId`, `originMs` (the bedtime or early start the night counts from), `nightMs` and `dawnMs` (when each started, `null` before), `source` (`sleep`, `inBed`, `clock`), `onsetMs` (what Dawn counts from), `pausedMs` and `awakeSinceMs`. It is stored, so a restart keeps the night; verdicts and time in bed are not, so a restart reads as silence and a fresh time in bed. `sleepVerdicts` has the last verdict per side while it is fresh.

## State object

```json
{
  "hub": {"name": "eight-pod", "version": "0.1.0", "mode": "control"},
  "limits": {"minLevel": -100, "maxLevel": 100},
  "left": {
    "isOn": true,
    "targetLevel": -20,
    "currentLevel": -32,
    "secondsRemaining": 43187,
    "targetC": 24.6,
    "waterC": 21.87,
    "power": -0.17,
    "bedC": {"side": 25.79, "out": 25.28, "center": 25.83, "inner": 25.65},
    "presence": {"out": 991.0, "center": 1226.0, "inner": 1508.0, "status": "good"}
  },
  "right": { "...": "same shape" },
  "water": {"hasWater": true, "isPriming": false, "needsPriming": false, "level": 0.81},
  "room": {"ambientC": 24.97, "humidityPct": 46.28},
  "frank": {"up": true, "connected": true, "ledBrightness": 10},
  "base": {"connected": true, "head": 10.0, "feet": 0.0, "targetHead": 10.0,
           "targetFeet": 0.0, "isMoving": false, "maxHead": 45.0, "maxFeet": 20.0},
  "speaker": {"connected": true, "volume": 30, "playingId": "ocean", "stopsAtMs": 1796828259647, "endel": false,
              "soundscapes": [{"id": "brown-noise", "name": "Brown noise", "symbol": "waveform"},
                              {"id": "pink-noise", "name": "Pink noise", "symbol": "waveform"},
                              {"id": "white-noise", "name": "White noise", "symbol": "waveform"},
                              {"id": "ocean", "name": "Ocean", "symbol": "water.waves"},
                              {"id": "chimes", "name": "Chimes", "symbol": "bell"}],
              "alarmTones": [{"id": "awaken", "name": "Awaken", "symbol": "sunrise"},
                             {"id": "rise", "name": "Rise", "symbol": "arrow.up.right"},
                             {"id": "bounce", "name": "Bounce", "symbol": "circle.dotted"},
                             {"id": "gallop", "name": "Gallop", "symbol": "hare"},
                             {"id": "sway", "name": "Sway", "symbol": "wind"},
                             {"id": "platinum", "name": "Platinum", "symbol": "sparkles"},
                             {"id": "custom-1a2b3c4d", "name": "Birdsong", "symbol": "music.note", "custom": true}]},
  "accessories": {"baseMs": 1796500000000, "speakerMs": 1796500000000},
  "timeZone": "Europe/London",
  "profiles": [ { "id": "...", "name": "Alex", "zone": "left", "isPaused": false, "...": "BedussiKit Profile" } ],
  "profileConflicts": [],
  "profileNameClashes": [],
  "coolFastUntilMs": [null, null],
  "nightStart": {"mode": "shadow", "earlyStarts": [
    {"profileId": "...", "bedtimeMs": 1796877000000, "startMs": 1796875220906, "reason": "turnedOn"}]},
  "followSleep": [{"profileId": "...", "originMs": 1796877000000, "nightMs": 1796880120000, "onsetMs": 1796879220000,
                   "source": "sleep", "pausedMs": 0, "awakeSinceMs": null, "dawnMs": null}],
  "sleepVerdicts": [{"state": "asleep", "sinceMs": 1796879220000, "atMs": 1796880090000}, null],
  "dailyPrime": {
    "enabled": true,
    "time": {"minutes": 840},
    "last": {"atMs": 1796853600000, "date": "2026-12-09", "outcome": "skipped", "reason": "the left side is on"}
  },
  "alarmRingingUntilMs": [null, null],
  "nextAlarmsMs": [1796886000000, null],
  "skippedAlarms": [],
  "profileStages": [{"stage": "night", "profileId": "...", "profileName": "Alex"}, null],
  "alarms": [{"id": "<alarm id>", "sides": ["left"], "startedAtMs": 1796853600000,
              "ringingUntilMs": 1796853780000, "snoozedUntilMs": null}],
  "presets": [{"id": "BED00000-0000-4000-8000-000000000001", "name": "Flat", "head": 0.0, "feet": 0.0, "symbol": "bed.double.fill"},
              {"id": "BED00000-0000-4000-8000-000000000002", "name": "Sleep", "head": 8.0, "feet": 4.0, "symbol": "moon.fill"}],
  "taps": {
    "left": {"double": {"type": "stopAlarm"}, "triple": null, "quad": null},
    "right": {"double": {"type": "stopAlarm"}, "triple": null, "quad": null}
  },
  "clock": {"trusted": true, "reason": "ntp", "ntpSynced": true, "lastJumpMs": null, "lastJumpAtMs": null},
  "presence": {
    "uncalibrated": true,
    "bedMode": "twoSleepers",
    "bedModeSetting": "auto",
    "left": {"state": "in", "why": "both", "atMs": 1796853600000, "capZ": 61.4, "piezoRange": 24350.0,
             "calibration": {"takenAtMs": 1796810000000, "manual": false, "stale": false, "bedC": 27.12},
             "lastRejected": null},
    "right": {"state": "unknown", "why": "noBaseline", "atMs": 1796853600000, "capZ": null, "piezoRange": 3020.0,
              "calibration": null, "lastRejected": null},
    "sessions": {"left": {"inAt": 1796845200000, "inBedMs": 8400000, "exits": 0, "inBedNow": true}, "right": null, "bed": null}
  },
  "meta": {
    "natsConnected": true,
    "lastMessageMs": 1796786728488,
    "frankHeartbeatMs": 1796786728487,
    "changedMs": 1796786727984
  }
}
```

Every value can be `null` until the hub has seen its source (within ~10 s).

| Field | Control mode | Shadow mode |
|---|---|---|
| `isOn` | frank `heatTime > 0` | `frzTherm.enabled` |
| `targetLevel` | frank `tgHeatLevel` (kept while off) | From `frzTherm.target`, steps of 10, `null` while off |
| `currentLevel` | frank `heatLevel` | From `frzTemp` water temperature |
| `secondsRemaining` | frank `heatTime` | `null` |
| `targetC`, `power` | `frzTherm` | `frzTherm` |
| `waterC` | `frzTemp` | `frzTemp` |
| `bedC`, `presence` | `bedTemp`, `capSense` (presence is raw, not calibrated) | Same |
| `water` | frank `priming`/`waterLevel`, plus `frzWater` | `frzWater` |
| `frank.up` | NATS heartbeat | NATS heartbeat |
| `frank.connected` | frank is on the hub's `dac.sock` | `null` |
| `timeZone`, `profiles` | The hub's schedule (`schedule.json`) | Same, not run |
| `profileConflicts` | Active profiles sharing a side ([Profile conflicts](#profile-conflicts)) | Same |
| `profileNameClashes` | Profiles sharing a name, stored by an older hub ([Profile names](#profile-names)) | Same |
| `coolFastUntilMs` | Left, right: Cool fast ends (Unix ms) | `[null, null]` |
| `dailyPrime` | The setting, and `last`: `null` or the last day's result, `outcome` `ran`, `skipped` or `failed`, with `reason` unless it ran | Same, never runs |
| `alarmRingingUntilMs` | Left, right: an alarm rings (vibrates, sounds, or both) until (Unix ms) | `[null, null]` |
| `nextAlarmsMs` | The next alarm on each side in Unix ms, left first. The hub includes snoozes and excludes skipped alarms. It reports `null` without a time zone, a running profile or an eligible alarm. The hub updates this value each second in control mode. | Same, worked out only when the schedule changes |
| `skippedAlarms` | Each entry identifies a wake that manual Off cancels on every side of its profile. The fields are `profileId`, `alarmId`, `fireMs`, `weekday` and `nextWeekMs`. Times use Unix milliseconds. Sunday is 1 in the time zone of the bed. | Phones clear alerts in shadow mode. |
| `profileStages` | Left, right: what the side's running profile (not paused, not Away) runs now, `null` when nothing does. `stage` is `bedtime`, `night` or `dawn` (the night's phase), `alarm` from an alarm's warm-up start until it stops ringing (a pending snooze counts), or `nap`; `profileId` and `profileName` name the profile. `null` while the clock is not trusted. Worked out when the schedule is published (each second in control mode) | `[null, null]` |
| `followSleep` | Tonight for each running profile ([Follow sleep](#follow-sleep)); each stays 24 h | `[]` |
| `sleepVerdicts` | Left, right: the sleep detector's last verdict (`state`, `sinceMs`, `atMs`), `null` when none arrived in the last 5 minutes. Refreshed when the schedule is published, so check `atMs` | `[null, null]` |
| `alarms` | Each ringing or snoozed alarm lists its `id` and active `sides`. While it rings, the hub sets `startedAtMs` and `ringingUntilMs`. During a snooze, it sets `snoozedUntilMs`. A scheduled alarm uses its saved ID. A nap adds `isNap: true` and `profileId`. Its temporary UUID stays the same across snoozes and restarts. The hub omits previews. | `[]` |
| `accessories` | When the hub first heard from the Base (`baseMs`) and its speaker (`speakerMs`), Unix ms, kept in `accessories.json`; `null` if never. Not every bed has them: apps hide controls for one never seen, and show one seen but not `connected` as offline | Same |
| `presets` | The Base's presets (`schedule.json`). A hub starts with BedussiKit's built-ins (Flat, Sleep, Relax, Read, same fixed ids), so a profile saved against them finds them | Same |
| `taps` | Tap actions per side for sides no unpaused profile has ([Tap gestures](#tap-gestures)) | Same, not run |
| `clock` | Whether schedules run, and why ([Clock](#clock)); `lastJumpMs` is the last jump's size (negative: back) | `null` |
| `presence` | In-bed detection and open sessions ([Presence](#presence)) | Same |

Shadow-mode levels use a provisional calibration measured on 2026-12-08: 0 → 27.0 °C, +50 → 36.2, −50 → 21.0, −20 → 24.6 (0.184 °C per level warm, 0.12 cool).

## Presence

Calibrated in-bed detection ([PRESENCE.md](PRESENCE.md)), updated every 10 s. Metrics only: it never changes the bed. An SSE event goes out when a side's `state`, `why`, calibration or open session changes, not for every new `capZ`.

| Field | Meaning |
|---|---|
| `uncalibrated` | `true` until Validation passes; show "uncalibrated" |
| `bedMode` | The bed mode in use: `twoSleepers`, `leftOnly`, `rightOnly` or `oneSleeper`. The setting below, or on `auto` from the active profiles that are not Away: any `both` profile is one sleeper, otherwise the sides with such a profile; none is two sleepers |
| `bedModeSetting` | `auto` (the default) or one of the four modes, set with `PUT /v1/sessions/settings` ([Session settings](#session-settings)). It decides which side's presence makes sessions, nothing else |
| `left`, `right`.`state` | `in`, `out` or `unknown`. Unknown is a data gap, not out of bed |
| `why` | `both` (in), `neither`, `capOnly` (load without pulse), `piezoOnly` (pulse without load), `noBaseline`, `noCap`, `noPiezo` (too few readings in the window) |
| `atMs` | Start of the 10 s window the reading is for. `null` before the first |
| `capZ`, `piezoRange` | The numbers behind it: summed capacitance z-score (threshold 50) and the range of per-second piezo means (threshold 10,000) |
| `calibration` | The side's empty-bed baseline: when (`takenAtMs`), `manual`, `stale` (over 7 days old, still used), bed temperature then (`bedC`, °C). `null` until the first |
| `lastRejected` | The last automatic baseline the sanity guard refused since the hub started: `{"atMs","channel","movedStd"}`, `channel` `out`, `cen` or `in` |
| `sessions` | Open sessions ([SESSIONS.md](SESSIONS.md)): `left`, `right` (two sleepers or one side) or `bed` (one sleeper), each `null` or `{"inAt","inBedMs","exits","inBedNow"}` |

Files in the state directory: `presence.json` (baselines, last automatic try, trackers, the session settings and the bed-mode setting; written at most once a minute, and at once when a setting changes) and `sessions.jsonl` (one closed session per line: `who` `left`/`right`/`bed`, `kind` `night`/`nap`, `inAt`, `outAt`, `inBedMs`, `exits`, `exitMs`, `unknownMs`, `dataGap`). Calibration runs every 24 h per side (hourly until the first baseline) and logs to the journal.

## Mapping to the app's `HubSnapshot`

| `HubSnapshot` | From |
|---|---|
| `hubName`, `hubVersion` | `hub.name`, `hub.version` |
| `left/right.isOn`, `targetLevel`, `currentLevel` | Same names (null → false / keep last) |
| `limits` | `limits` |
| `isPriming`, `hasWater` | `water.isPriming`, `water.hasWater` |
| `profiles` | An empty `profiles` list clears the profiles in the snapshot. An omitted list preserves the previous profiles. |
| `isControlling` | `hub.mode` equals `control`. A mode change updates the snapshot even if all profiles stay the same. |
| `left/right.coolFastUntil` | `coolFastUntilMs` |
| `activeAlarms` | The app matches scheduled alarms by saved alarm ID and naps by `profileId`. Shadow mode clears the list. |
| `unmatchedRing` | The first live alarm without a matching profile. Stop sends `stopAlarm` with the original `alarmId`. The app excludes previews and snoozes. |
| Tap settings | Each profile's `taps` (the profile editor) |
| Base | `base` |
| `presets` | `presets`; the app sends `savePreset`/`deletePreset` and shows "Automatic" when the state has them (see [notes/base-presets.md](notes/base-presets.md)) |
| Speaker, soundscapes | `speaker` (`connected` is the Base's audio sink; null before the first check) |
| Everything else | Not on the hub yet; the app keeps its own values |

`HubClient.send`: `setLevel`, `setPower`, `coolFast`, `prime`, `saveProfile`, `deleteProfile`, `startNap`, `cancelNap`, `stopAlarm`, `snoozeAlarm` (9 minutes) and `previewAlarm` map to the commands above; the rest throw `HubError.rejected` without a request. `setTapAction` maps to `.setTapAction(side, gesture, action)`.

## Running it

| Task | How |
|---|---|
| Install or update | `tools/hub/install.sh <version>` installs a signed release ([RELEASES.md](RELEASES.md)); `tools/hub/install.sh --dev` builds this checkout (needs `rustup component add llvm-tools`). Both install the boot units and keep mode, TLS identity and devices. |
| Pair | `tools/hub/pair.sh` |
| Take over / give back | `tools/hub/takeover.sh`, `tools/hub/restore.sh` |
| Remove | `tools/hub/remove.sh` (restores `dac` first; `PURGE=1` also deletes the identity and devices) |
| Logs | `journalctl -u bedussi-hub`, or the app (Settings → Hub → Logs, `GET /v1/logs`). The service runs at `Nice=10`, `CPUQuota=20%`, `MemoryMax=64M`. |

## MQTT

Home Assistant over MQTT. Legacy: the native integration
(`custom_components/bedussi`, [HOME-ASSISTANT.md](HOME-ASSISTANT.md)) uses the
routes above instead and replaces this once it is proven. Off by default. `PUT /v1/mqtt` takes any of:

```json
{
  "enabled": true,
  "host": "192.168.1.50",
  "port": 1883,
  "tls": false,
  "username": "bedussi",
  "password": "…",
  "caCert": "-----BEGIN CERTIFICATE-----\n…",
  "discoveryPrefix": "homeassistant"
}
```

- Fields left out keep their value. `username`, `password` and `caCert` are
  cleared with `null` or `""`.
- `tls` without `port` moves a default port: 1883 ↔ 8883.
- `caCert` is PEM, the CA that signed the broker's certificate. Without it,
  TLS trusts the hub's system CAs.
- 400: no `host` when enabling, a `password` without a `username`, a
  `discoveryPrefix` with `+`, `#` or slashes at the ends, or `caCert` not PEM.
- The settings, password included, are stored in
  `/persistent/bedussi/mqtt.json` (mode 600, on the card). The password is
  never in a reply or a log line.
- A change reconnects at once.

`GET /v1/mqtt` (and the `PUT` reply):

```json
{
  "enabled": true, "host": "192.168.1.50", "port": 1883, "tls": false,
  "username": "bedussi", "hasPassword": true, "hasCaCert": false,
  "discoveryPrefix": "homeassistant", "baseTopic": "bedussi/bedussi_0123456789ab",
  "status": {"state": "connected", "connectedSinceMs": 1765177200000, "lastError": null, "lastErrorMs": null}
}
```

`status.state` is `off`, `connecting`, `connected` or `error` (`lastError`
says why, e.g. `wrong username or password`; the hub retries after 2 s,
doubling to 60 s).

**On the broker.** The hub's client id and topic root use its node id,
`bedussi_` plus the first 12 hex digits of its TLS certificate fingerprint.

| Topic | Retained | What |
|---|---|---|
| `bedussi/<node>/availability` | yes | `online` once connected; `offline` as the last will (the broker sends it if the program stops or the link dies) and when MQTT is turned off |
| `bedussi/<node>/<object>` | yes | Each entity's state, published when it changes (checked once a second). `None` means unknown |
| `bedussi/<node>/<object>/set` | no | Commands from HA. Retained messages here are ignored |
| `<prefix>/<component>/<node>/<object>/config` | yes | HA discovery. An entity that goes away (a deleted profile or preset) gets an empty config, which removes it from HA |
| `<prefix>/status` | | HA's birth: on `online` the hub sends discovery and every state again |

A command on a `set` topic becomes the matching `POST /v1/commands` body
(`setLevel`, `setPower`, `moveBase`, `setVolume`, `playSound`, `stopSound`,
`stopAlarm`, `snoozeAlarm`, or `saveProfile` with `isPaused` / `isAway`
changed; the Snooze button sends one `snoozeAlarm` per alarm ringing now)
and runs through the same code as the app's, so the same rules
apply: shadow mode refuses direct control, and a profile change that would
put two active profiles on a side is refused. A refusal is logged and shown
on the `last_error` entity; the entity keeps its real state. Commands run in
order on their own thread, so a slow Base move doesn't stall the link.

The client is the hub's own (MQTT 3.1.1, QoS 0, keepalive 60 s, TLS through
the API's rustls): no new crates.

## Storage

Basic metrics mode (`docs/notes/storage.md`). The hub keeps SQLite at
`/persistent/bedussi/bedussi.db`, on the card. Table `buckets`: one row per
side per 10-second window, holding presence's summaries:

- capacitance count, sums and sums of squares per channel (`out`, `cen`, `in`),
- the count, min and max of the per-second piezo means,
- the bed temperature count and sum (°C; files from before 2026-12-10 held
  the sensor's hundredths of a degree and are converted once when the hub
  opens them, session summaries included),
- whether the bed was priming.

That is about 2 MB a day. Rows older than 30 days are pruned daily, and
buckets are written once a minute. Full-rate raw data (~650 MB a day) is
not kept; the v2 deep mode covers it (`docs/DEFERRED.md`).

Table `vitals`: heart rate, breathing, HRV and movement per side per 10 s window
(`side`, `start_ms`, `hr`, `hr_q`, `br`, `br_q`, `hrv`, `hrv_q`, `movement`), written with
the buckets and pruned with them. Only windows where the side showed a pulse
have a row (well under 1 MB a day). Table `sessions`: closed sessions with
their summaries, kept forever, each with a `source` (`hub`, or `free-sleep`
for nights imported when a hub moved from free-sleep) and its hand-edit
marks (`edited`, `deleted`, and `original`: the kind and times from before
the first edit, as JSON). Table
`imported_vitals`: those imported nights' readings (`source`, `side`,
`at_ms`, `hr`, `br`, `hrv`), apart from `vitals`, never pruned. See [Sessions and metrics](#sessions-and-metrics).

## Sessions and metrics

All uncalibrated ([PRD](PRD.md) 5.7); HRV is experimental. Nothing here
changes the bed.

**Vitals.** The hub runs `crates/vitals` on the raw piezo stream (500 samples
a second per side) and, every 10 s, for each side whose piezo shows a pulse
(the presence threshold, so every in-bed window), works out:

- `hr`: heart rate, beats a minute, over the last 30 s;
- `br`: breathing rate, breaths a minute, over the last 60 s (null when
  there's no heart rate: the water pump looks like breathing on an empty bed);
- `hrv`: RMSSD of the beat intervals over the last 300 s, ms, the measure
  Eight Sleep reports (and imports store as `hrv`). Hubs before 2026-12-10
  stored SDNN here, which reads several times higher; older points and
  session summaries keep that value;
- `movement`: how much the sleeper moved in the window's 10 s, as the share
  of its seconds that were movement seconds, 0 to 1 (0.3 is 3 of the 10). A
  second is a movement second when the piezo's 1–10 Hz RMS over it is above
  4 times the median of the 300 s before it. Null for the first 30 s after
  the signal starts, and on points from hubs before 2026-12-11. It has no
  quality. The sleep detector counts the same seconds
  ([AUTOPILOT.md](AUTOPILOT.md)), so the charts and the detector agree on
  what movement is.

Each comes with a quality from 0 to 1 (`hrQuality`, `brQuality`,
`hrvQuality`; for HRV, the share of the 300 s covered by good beats). A value
below its minimum quality is null, but the quality is still given. How it is
worked out is in the crate's docs. It costs about 0.05 % of one hub core.

**A point** (one side, one 10 s window):

```json
{"side":"left","startMs":1796800000000,"hr":58.0,"hrQuality":0.71,
 "br":14.2,"brQuality":0.66,"hrv":48.0,"hrvQuality":0.82,"movement":0.1,
 "bedTemp":30.5}
```

Every window the hub has a bucket for is a point. `hr` to `movement` are
null where nothing was computed (no pulse); `bedTemp` is the bucket's mean bed
temperature in °C (the mean of the side's `out`, `cen` and `in` sensors, as
`/v1/state` `bedC`), null without readings.

**A session** ([SESSIONS.md](SESSIONS.md)). The newest one may still be open: a night is stored once the sleeper is up (SESSIONS.md rule 10), and if they go back to bed it keeps its `id` and gets a later `outMs` and new figures when it closes:

```json
{"id":12,"who":"left","kind":"night","date":"2026-12-09",
 "inMs":1796770800000,"outMs":1796799600000,"inBedMs":27360000,
 "exits":1,"exitMs":480000,"unknownMs":0,"dataGap":false,
 "stretches":[[1796770800000,1796782200000],[1796782680000,1796799600000]],
 "summary":{"hr":{"avg":58.3,"low":54.0,"high":63.1,"coverage":0.92},
            "br":{"avg":14.1,"low":12.9,"high":15.4,"coverage":0.85},
            "hrv":{"avg":47.0,"low":31.2,"high":66.0,"coverage":0.8},
            "bedTemp":{"avg":30.1,"low":29.6,"high":30.8,"coverage":1.0},
            "movement":0.034,"windows":2742},
 "source":"hub","edited":false,"deleted":false,"original":null,
 "uncalibrated":true}
```

- `who`: `left`, `right`, or `bed` (one sleeper across both sides).
- `source`: `hub` for the hub's own sessions, `free-sleep` for nights
  imported from free-sleep when the hub moved over
  ([migrating-from-free-sleep.md](migrating-from-free-sleep.md#health-history)).
  An imported session's summary is over free-sleep's own readings (one every
  few minutes, whole numbers) in its in-bed stretches: `windows` counts those
  readings, `coverage` the share that had the measure, `bedTemp` is null.
  `GET /v1/sessions/<id>` for one gives `"windowSecs":null` and those
  readings as points, with null qualities and `bedTemp`.
- `date`: the wake date in the bed's time zone (UTC until one is set).
- `stretches`: the in-bed periods. Sessions from before stretches were kept
  (imported from `sessions.jsonl`) have none; their summary covers in to out.
- `summary`: over the in-bed stretches only. `avg` is the mean of the 10 s
  values, `low` and `high` their 10th and 90th percentiles, `coverage` the
  share of in-bed windows that had a value. A measure with no values is null.
  For `bed`, each window takes the side with the better quality. Worked out
  when the session closes, and again when a hand edit or a rebuild moves
  its stretches. Units: `hr` beats a minute, `br` breaths a minute, `hrv`
  ms, `bedTemp` °C.
- `summary.movement`: the share of the in-bed time spent moving, 0 to 1,
  to 3 decimals (0.034 is 3.4 %): the mean of the in-bed windows'
  `movement` (above). A plain number, not an `avg`/`low`/`high` object,
  and not rounded to one decimal like those. Windows without a `movement`
  are left out of the mean; for `bed`, each window takes the side that
  moved more. Null when no window has one (points from hubs before
  2026-12-11, imported sessions), and on sessions summarised before the
  hub had this field, until a hand edit or a rebuild works their summary
  out again. Older hubs leave the key out: read absent as null.
- `edited`, `deleted`, `original`: the [hand-edit](#hand-edits) marks.
  `original` is `{"kind","inMs","outMs"}` from before the first edit, null on
  a session nobody edited.

### Session settings

One set for the whole bed ([SESSIONS.md](SESSIONS.md#settings)), kept in
`presence.json`. `GET /v1/sessions/settings`:

```json
{"settings":{"shortestMinutes":15,"nightMinutes":180,"longExitMinutes":120,
             "onChange":"forwardOnly"},
 "bedMode":"auto","bedModeInUse":"twoSleepers",
 "rebuild":{"running":false,"retentionDays":30,
            "last":{"reason":"settings","atMs":1796853600000,
                    "fromMs":1794261600000,"toMs":1796853600000,
                    "added":1,"changed":2,"removed":0,"unchanged":41,
                    "protected":1,"error":null}}}
```

| Field | Values |
|---|---|
| `shortestMinutes` | Shortest session: 1 to 1440 |
| `nightMinutes` | Night cutoff: 1 to 1440, not under `shortestMinutes` |
| `longExitMinutes` | Long-exit limit: 15 to 720 |
| `onChange` | `forwardOnly` or `rebuild` |
| `bedMode` | `auto`, `twoSleepers`, `leftOnly`, `rightOnly` or `oneSleeper`. `bedModeInUse` is what `auto` comes to now |

`PUT /v1/sessions/settings` takes any of those five fields, flat
(`{"nightMinutes":240,"bedMode":"leftOnly"}`), and changes only the ones
sent. A value out of range, an unknown field or a night cutoff under the
shortest session is 400 and changes nothing.

- New values count from the next reading: an open session carries on under
  them.
- When `shortestMinutes`, `nightMinutes` or `longExitMinutes` changes and
  `onChange` is `rebuild` (as sent or as it was), a rebuild starts
  (`rebuild.running` is true in the reply). Changing only `onChange` or
  `bedMode` rebuilds nothing.
- A new bed mode takes hold within 10 s and drops the sessions that were
  open (they belong to the old mode's trackers).

### Hand edits

`PATCH /v1/sessions/<id>` fixes a session the sensor got wrong
([SESSIONS.md](SESSIONS.md#hand-edits)). Any of:

- `kind`: `night` or `nap`.
- `inMs`, `outMs`: new in and out times. `outMs` must be after `inMs`, at
  most 36 h later, and the time must not overlap another session of the same
  `who` (409). The in-bed stretches are cut to the new times and the first
  and last stretched to reach them; `inBedMs`, `exits`, `exitMs`,
  `unknownMs`, `date` and (where the hub still has the 10 s data) `summary`
  follow. The kind does not: it changes only when the edit names one.
- `deleted`: `false` brings a deleted session back (409 when another session
  has taken its time since). `true` is the same as `DELETE`.

An edit that changes the kind or a time sets `edited` and, the first time,
`original`. `DELETE /v1/sessions/<id>` sets `deleted`: the row stays, so a
rebuild never brings the session back, but `GET /v1/sessions` leaves it out
unless `?deleted=true`. A deleted session takes no other edit until it is
brought back. Edits work on imported sessions too. The stored 10 s data is
never changed.

### Rebuilds and hindsight

A rebuild runs the presence detector and the session rules again over the
stored 10 s buckets, with the baselines, session settings and bed mode of
the moment it starts ([SESSIONS.md](SESSIONS.md#rebuilding)). It starts
three ways: a settings change with `onChange` `rebuild`, `POST
/v1/sessions/rebuild`, and a session closing (hindsight). One runs at a
time; it takes a few seconds and never touches the bed or live presence.

- It covers the time the hub still has buckets for (30 days at most).
  Hindsight covers only the sessions that closed and the day before them,
  and nothing from before the last settings change, so `forwardOnly` holds.
- Per tracker (`left`, `right` or `bed`, by the bed mode in use) it stops
  where that tracker's open session began.
- It replaces only the hub's own sessions that nobody edited or deleted and
  that lie wholly in that time. Hand-edited, deleted and imported sessions,
  sessions that began earlier, and `bed` sessions when the mode now tracks
  the sides (or the other way round) are protected: a rebuilt session that
  overlaps one is dropped, and what was stored under it stays.
- A rebuilt session that starts when a stored one did keeps its `id`; one
  that comes out the same is not written. Others are added or removed.

`rebuild.last` is the last rebuild since the hub started (null before the
first): `reason` (`settings`, `manual` or `hindsight`), when it started
(`atMs`), the time it covered (`fromMs`, `toMs`), how many sessions it
`added`, `changed`, `removed` and left `unchanged`, how many rebuilt
sessions a protected one held back (`protected`), and `error` (for example
a side with no baseline yet, which rebuilds nothing).

> [!NOTE]
> A rebuild judges old buckets against today's baseline, not the one of
> that day. The capacitance baseline drifts little (PRESENCE.md, empty-bed
> sweep), but a rebuild after a manual calibration with something on the
> bed would see the past wrongly. Recalibrate on an empty bed first.

Before this table, closed sessions went to `sessions.jsonl` in the hub's
folder. The hub moves that file into the table once at start and renames it
`sessions.jsonl.imported`.

To replay a capture through the vitals engine and time it:

```sh
gzcat captures/<night>/night/*.txt.gz | cargo run --release -p vitals --bin vitals-replay -- -
```

## Presence labels

Ground truth for tuning presence ([PRESENCE.md](PRESENCE.md), Validation): the
app's "In bed" and "Out of bed" keys, per side. A label changes nothing on the
bed, so labels are taken in shadow mode too. They live in table `labels` of the
same SQLite file (`id`, `side` 0 left / 1 right, `state` 1 in / 0 out, `at_ms`,
`device`, `created_ms`), so `GET /v1/export` carries them. They are kept until
deleted, not pruned with the buckets. `device` is the paired device that made it.

To score a night against them:

```sh
curl -k --pinnedpubkey "sha256//$PIN" -H "Authorization: Bearer $TOKEN" \
  https://192.168.1.50:8790/v1/presence/labels.txt > labels.txt
gzcat captures/<night>/night/*.txt.gz | cargo run -p presence --bin presence-replay -- --labels labels.txt -
```

`PIN` is the `spkiPin` and `TOKEN` a paired device's token ([Pairing with curl](#pairing-with-curl)).
