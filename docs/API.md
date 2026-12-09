# Hub API (v1)

The local API `bedussi-hub` serves to the iOS app, over HTTPS on port 8790.

The hub runs in one of two modes (`/persistent/bedussi/mode`):

- **shadow**: Eight Sleep's software runs the bed. The hub reads the Pod's
  NATS bus and serves the state; commands answer 409.
- **control**: Eight Sleep's `dac` is stopped and masked. The hub serves
  `dac.sock`, polls `frank` once a second and runs temperature commands.

Switch with `tools/hub/takeover.sh` and `tools/hub/restore.sh`. `frank` keeps
the bed as it is during the switch and if the hub program stops
(`captures/2026-12-08/cutover/FINDINGS.md`).

## Security (PRD 5.11)

- **TLS only.** The hub makes a self-signed ECDSA P-256 certificate on first
  start (`/persistent/bedussi/tls/`). The app does not validate it against a
  CA; it pins the certificate's SHA-256 from the pairing QR code and refuses
  any other. Plain HTTP gets no answer.
- **QR pairing.** A pairing code is 128 random bits, works once, and expires
  after 10 minutes. The hub stores only its SHA-256.
- **A token per phone.** Pairing returns a 256-bit token the phone keeps in
  the Keychain. The hub stores only its SHA-256 (`devices.json`, mode 600).
  Every route except `/v1/health` and `/v1/pair` needs
  `Authorization: Bearer <token>`; anything else gets 401 on every path.
- **Revocation.** Any paired phone can list devices and remove one; its token
  stops working at once.
- LAN only: the hub opens no port to the internet and uses no relay.

### Pairing flow

1. Show a QR code: `tools/hub/pair.sh` (first phone, from the Mac), or
   `POST /v1/pairing-codes` from an already-paired phone.
2. The QR holds
   `bedussi://pair?host=<ip>&port=8790&fp=<sha256 of cert DER, hex>&code=<32 hex>&name=<hub name>`.
3. The app connects to `https://<host>:<port>`, accepts the server only if
   SHA-256(leaf certificate DER) equals `fp`, and sends
   `POST /v1/pair {"code": "<code>", "deviceName": "Alex's iPhone"}`.
4. Reply `{"deviceId": "...", "token": "<64 hex>"}`. The app stores `host`,
   `port`, `fp` and `token`, and pins `fp` on every later connection.

On iOS this means a `URLSessionDelegate` that handles
`NSURLAuthenticationMethodServerTrust`: take the leaf certificate from the
`SecTrust`, hash its DER with SHA-256, compare with `fp`, and use
`.useCredential` only on a match. Hostname and CA checks are skipped by
design; the pin replaces them.

For curl: `tools/hub/pair.sh` prints the URL; `bedussi-hub pair` on the hub
also prints `spkiPin` for `curl -k --pinnedpubkey sha256//...`.

## Routes

| Route | Auth | Reply |
|---|---|---|
| `GET /v1/health` | no | `{"ok":true,"name":"eight-pod","version":"0.1.0","mode":"shadow"}` |
| `POST /v1/pair` | code | `{"deviceId","token"}`; 403 bad or used code; 400 bad body or name (1–64 printable chars) |
| `GET /v1/state` | yes | the state object below |
| `GET /v1/events` | yes | SSE: `event: state` with the full state as `data`, on connect and after each change (at most 1/s); `: keepalive` every 15 s |
| `POST /v1/commands` | yes | see Commands |
| `POST /v1/pairing-codes` | yes | `{"code","expiresMs","url"}`: a QR URL for another phone, using the `Host` the caller connected to |
| `GET /v1/devices` | yes | `{"devices":[{"id","name","createdMs","lastSeenMs"}],"you":"<your id>"}` |
| `DELETE /v1/devices/<id>` | yes | `{"ok":true}`; 404 unknown id |

Other methods on these paths give 405; other paths 404. Errors are
`{"error":"<text>"}`.

## Commands

`POST /v1/commands` with one JSON command. `zone` is `left`, `right` or
`both`. Levels are -100..100 (the app's −10..+10 × 10).

| Command | frank | Notes |
|---|---|---|
| `{"type":"setLevel","zone":"left","level":-20}` | `11` / `12` level | Clamped to the hub's `limits`. Does not switch the side on. |
| `{"type":"setPower","zone":"both","isOn":true}` | `9` / `10` seconds | On = 12 hours (frank needs a duration; schedules will manage it). Off = 0. |
| `{"type":"prime"}` | `13` | Starts priming. Not yet tried on hardware. |

| Reply | When |
|---|---|
| 200 `{"ok":true}` | frank acknowledged every frame. The next state event shows the change. |
| 409 | shadow mode |
| 400 | malformed command |
| 501 | a `type` the hub does not handle yet (alarms, schedules, Base, speaker, mode, profiles) |
| 502 | frank not connected, or it refused a frame |
| 504 | no answer from frank within 10 s |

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
  "frank": {"up": true, "connected": true},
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
| `targetLevel` | frank `tgHeatLevel` (kept while off) | from `frzTherm.target`, steps of 10, `null` while off |
| `currentLevel` | frank `heatLevel` | from `frzTemp` water temperature |
| `secondsRemaining` | frank `heatTime` | `null` |
| `targetC`, `power` | `frzTherm` | `frzTherm` |
| `waterC` | `frzTemp` | `frzTemp` |
| `bedC`, `presence` | `bedTemp`, `capSense` (presence is raw, not calibrated) | same |
| `water` | frank `priming`/`waterLevel`, plus `frzWater` | `frzWater` |
| `frank.up` | NATS heartbeat | NATS heartbeat |
| `frank.connected` | frank is on the hub's `dac.sock` | `null` |

Shadow-mode levels use a provisional calibration measured on 2026-12-08:
0 → 27.0 °C, +50 → 36.2, −50 → 21.0, −20 → 24.6 (0.184 °C per level warm,
0.12 cool).

## Mapping to the app's `HubSnapshot`

| `HubSnapshot` | From |
|---|---|
| `hubName`, `hubVersion` | `hub.name`, `hub.version` |
| `left/right.isOn`, `targetLevel`, `currentLevel` | same names (null → false / keep last) |
| `limits` | `limits` |
| `isPriming`, `hasWater` | `water.isPriming`, `water.hasWater` |
| everything else (mode, profiles, schedules, alarms, Base, speaker) | not on the hub yet; the app keeps its own values |

`HubClient.send`: `setLevel`, `setPower` and `prime` map to the commands
above; the rest get 501 for now.

## Running it

- Install or update: `tools/hub/install.sh`. Builds a static aarch64 binary
  (needs `rustup component add llvm-tools`), installs
  `bedussi-hub.service`, keeps mode, TLS identity and devices.
- Pair: `tools/hub/pair.sh`.
- Take over / give back: `tools/hub/takeover.sh`, `tools/hub/restore.sh`.
- Remove: `tools/hub/remove.sh` (restores `dac` first; `PURGE=1` also
  deletes the identity and devices).
- Logs: `journalctl -u bedussi-hub`. The service runs at `Nice=10`,
  `CPUQuota=20%`, `MemoryMax=64M`.
