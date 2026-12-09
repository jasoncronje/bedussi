# Hub API (v1, shadow mode)

The local HTTP API `bedussi-hub` serves to the iOS app. Shadow mode is
read-only: Eight Sleep's software still runs the bed, and the hub reports what
it sees on the Pod's NATS bus (`captures/2026-12-08/nats/FINDINGS.md`).

**Not final.** PRD 5.11 requires encrypted transport and QR pairing. This
version is plain HTTP on the home network with one shared bearer token. It
must not carry commands until TLS and pairing are in. See "Security" below.

## Base URL and auth

- `http://<hub>:8790`. The hub on the dev network is `192.168.1.50`.
- Every route except `/v1/health` needs `Authorization: Bearer <token>`.
- The token is 64 hex characters in `/persistent/bedussi/token` on the hub,
  created on first start (root-only, mode 600). Read it with
  `ssh -i ~/.ssh/bedussi_pod -p 8822 root@<hub> cat /persistent/bedussi/token`.
- No token or a wrong one: `401 {"error":"unauthorized"}`, on every path, so an
  unpaired client learns nothing about the routes.

## Routes

| Route | Auth | Reply |
|---|---|---|
| `GET /v1/health` | no | `{"ok":true,"name":"eight-pod","version":"0.1.0","mode":"shadow"}` |
| `GET /v1/state` | yes | the state object below |
| `GET /v1/events` | yes | `text/event-stream`: `event: state` with the full state object as `data`, once on connect and after each change (at most 1/s); `: keepalive` comment every 15 s |
| `POST /v1/commands` | yes | `409` in shadow mode |

Other methods on these paths give `405`; other paths `404`. Errors are
`{"error":"<text>"}`.

## State object

```json
{
  "hub": {"name": "eight-pod", "version": "0.1.0", "mode": "shadow"},
  "left": {
    "isOn": true,
    "targetLevel": 0,
    "currentLevel": -43,
    "targetC": 27.18,
    "waterC": 21.87,
    "power": 0.45,
    "bedC": {"side": 25.79, "out": 25.28, "center": 25.83, "inner": 25.65},
    "presence": {"out": 991.0, "center": 1226.0, "inner": 1508.0, "status": "good"}
  },
  "right": { "...": "same shape" },
  "water": {"hasWater": true, "isPriming": false, "needsPriming": false, "level": 0.81},
  "room": {"ambientC": 24.97, "humidityPct": 46.28},
  "frank": {"up": true},
  "meta": {
    "natsConnected": true,
    "lastMessageMs": 1796786728488,
    "frankHeartbeatMs": 1796786728487,
    "changedMs": 1796786727984
  }
}
```

Every value can be `null` until the hub has seen the message it comes from
(within ~10 s of start).

| Field | Meaning | Source |
|---|---|---|
| `isOn` | side is heating/cooling | `frzTherm.enabled` |
| `targetLevel` | set point, -100..100 in steps of 10 (app −10..+10 × 10). `null` while off | `frzTherm.target`, provisional calibration |
| `currentLevel` | water temperature as a level | `frzTemp`, same calibration |
| `targetC` | thermal unit's water target, °C; 27.0 while off | `frzTherm.target` |
| `waterC` | water loop temperature, °C | `frzTemp` |
| `power` | + heating, − cooling, about ±0.8 at full drive | `frzTherm.power` |
| `bedC` | bed surface sensors, °C | `bedTemp` |
| `presence` | raw capacitive readings, **not yet calibrated** to in/out of bed | `capSense` |
| `water.level` | tank level 0..1, when the sensor says it is valid | `frzWater` |
| `frank.up` | `frank`'s thermal subsystem reports up | `device.heartbeat.frank` |
| `meta.frankHeartbeatMs` | unix ms of the last heartbeat (1/s); stale means `frank` is down | |

### Level calibration (provisional)

Measured on the left side, 2026-12-08: level 0 → 27.0 °C, +50 → 36.2 °C,
−50 → 21.0 °C. Warm and cool use separate slopes (0.184 and 0.12 °C per
level). Beyond ±50 is extrapolated. The app's `Temperature` enum uses
free-sleep's symmetric formula instead; the two should be reconciled when
more points are measured.

## Mapping to the app's `HubSnapshot`

| `HubSnapshot` | From |
|---|---|
| `hubName`, `hubVersion` | `hub.name`, `hub.version` |
| `left/right.isOn` | `isOn` (null → false) |
| `left/right.targetLevel` | `targetLevel` (null → keep last) |
| `left/right.currentLevel` | `currentLevel` |
| `isPriming`, `hasWater` | `water.isPriming`, `water.hasWater` |
| everything else (mode, profiles, schedules, alarms, Base, speaker) | not known to the hub in shadow mode; the app keeps its own values |

`HubClient.send` maps to `POST /v1/commands`, which answers 409 until cutover.

## Security

- Plain HTTP: anyone on the home Wi-Fi who can watch traffic can read the
  token and the bed's state (temperatures, raw presence). They cannot change
  anything, because shadow mode has no write path.
- Before any command route works: TLS with a hub certificate pinned at QR
  pairing, a key per phone, and revocation (PRD 5.11).

## Running it

- Install or update: `tools/hub/install-shadow.sh` (builds a static aarch64
  binary, installs `bedussi-hub.service`, starts it).
- Remove: `tools/hub/remove-shadow.sh` (keeps the token unless `KEEP_TOKEN=0`).
- Logs: `journalctl -u bedussi-hub` on the hub.
- The service runs at `Nice=10`, `CPUQuota=20%`, `MemoryMax=64M`; it uses
  about 0% CPU and a few MB.
