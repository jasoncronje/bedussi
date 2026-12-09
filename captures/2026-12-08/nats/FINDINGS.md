# Stage 2: NATS shadow-mode source, 2026-12-08

Method: passive subscriptions on the hub's local NATS (`127.0.0.1:4222`, no
auth, `nats-server --name eight -js`). Read-only; nothing published.
Tools: `tools/capture/natspeek.py` (sample every subject),
`tools/capture/natsrec.py` (record changes), `tools/capture/cbordec.py`
(decode the logs). Hub clock is UTC; Mac is UTC-8.

## What is on the bus (60 s sample)
| Subject | Rate | Payload | Content |
|---|---|---|---|
| `device.heartbeat.frank` | 1/s | JSON | `{"subsystems":{"frozen":{"up":true}},"ts":ms,"v":1}` |
| `rawmem.frz.therm` | 0.1/s | CBOR | per side: `target` °C (f32), `power` (-1..1), `valid`, `enabled` |
| `rawmem.frz.temp` | 0.1/s | CBOR | water temp per side, `amb`, `hs` (heatsink); centi-°C |
| `rawmem.frz.health` | 0.1/s | CBOR | per side TEC current, pump mode/rpm/water, flowrate; fan rpm |
| `rawmem.frz.water` | 0.1/s | CBOR | `hasWater`, `isPriming`, `needsPriming`, `capLevel` |
| `rawmem.sens.bedtemp` | 0.1/s | CBOR | `amb`, `mcu`, `hu` (humidity, centi-%), per side `side/out/cen/in` centi-°C |
| `rawmem.sens.capsense` | 2/s | CBOR | presence per side `out/cen/in`, `status` |
| `rawmem.sens.piezo` | 1/s | CBOR | `piezo-dual` 500 Hz raw (heart/breath) |
| `rawmem.sens.lps` | 1/s | CBOR | pressure arrays |
| `rawmem.sens.health` | 0.1/s | CBOR | per side `connected` |
| `rawmem.log` | bursty | CBOR | frank + MCU debug log lines |

`raw.>` is mapped to `rawmem.>` (`/etc/nats.conf`); JetStream streams `raw`
and `raw_mem` exist and Capybara reads and purges `raw_mem`.

**No thermal-*setting* topic** (app level, schedule, alarm): those live in the
app/cloud and reach frank over `dac.sock`. But `frzTherm` carries the effective
state per side, which is what the app needs to show.

## Control events are visible in `rawmem.log`
- `dac_loop|dac_loop command: 11 payload: 0`: the dac.sock command frank
  received (side on at level 0).
- `[frozen] -> FW: command set_side left enabled (NNNN)`: the target sent to
  the MCU, centi-°C. Dragging the slider emits intermediate values.
- Turning a side off produced no log line; `frzTherm.enabled` went false.

## Level → target (left side, slow sweep, `sweep2.log`)
| App level | MCU `set_side` | `frzTherm.target` |
|---|---|---|
| off | (none) | 27.0, `enabled: false` |
| 0 | 2700 | 27.18 |
| +5 | 3078 → 3456 → … | 36.12–36.24 |
| −5 | 3258 → 2460 → 2100 | 21.0 |

Asymmetric: ~+1.85 °C per step warm, ~−1.2 °C per step cool. Only three
points; ±10 and intermediate steps not yet measured. `power` goes to ±0.8
while heating/cooling and decays near target. Sweep 1 (`sweep1.log`) was too
fast to attribute (steps under the 10 s publish interval).

## Gaps in `raw-sensor`
Decodes `piezo-dual`, `capSense`, `bedTemp`, `frzTemp`, `frzHealth`, `log`.
Missing: **`frzTherm`** (key for the app), `frzWater`, `lps`, `sensHealth`.
