# Stage 2: cutover probe, 2026-12-08

Method: `tools/hub/takeover_probe.py` on the hub, 03:45–03:49 UTC. It stopped
Eight Sleep's `dac.service` (node, `device-api-client`), served
`/persistent/deviceinfo/dac.sock` itself, drove `frank`, then restarted
`dac.service`. A `systemd-run` timer would have restarted `dac` after 20 min
if the script died. NATS recorded alongside (`nats.log`, decode with
`tools/capture/cbordec.py`). Log: `probe.log`.

## Results
1. **frank connects to whoever serves `dac.sock`.** It was connected 0.0 s after
   we listened (it retries about every 20–30 s, logging
   `dac_loop connect err: 2` = ENOENT, while nothing listens).
2. **Commands work as free-sleep documents.** Frames `<n>\n<arg>\n\n`; frank
   answers `0\n\n` to a set.
   - `11\n-20\n\n` (TEMP_LEVEL_LEFT −20) then `9\n600\n\n` (LEFT_TEMP_DURATION
     600 s): left on, `frzTherm.target` 24.6 °C, `heatTimeL` counting down.
   - `9\n0\n\n` then `11\n0\n\n`: left off within 1 s (`set_side left disabled`).
3. **frank runs on its own with no controller (PRD 5.10 question).** With
   `dac.sock` gone for 90 s, left stayed on at −20, the TEC kept cooling, and
   `heatTimeL` kept counting (541 → 448). Nothing switched off.
4. **Restore is clean.** `systemctl start dac.service`: `dac` logged
   `franken connected` 2 s later and resumed `14\n\n` polling once a second
   (checked with strace on frank's fd 12).

## Status reply (`14\n\n`), keys seen
`tgHeatLevelL/R` (set level), `heatLevelL/R` (current level, frank's own
estimate), `heatTimeL/R` (seconds left on), `priming`, `needsPrime`,
`primingState`, `waterLevel`, `hasCap`, `settings` (hex CBOR,
`{v:1, gl:400, gr:400, lb:100}`), `doubleTap/tripleTap/quadTap`,
`dismissAlarm` (per-side counters), `peripheralState`, `blanketState`,
sensor and pillow labels. ~1.2 KB, newline-separated `key = value`.

## Calibration point
Level −20 → `frzTherm.target` 24.6 °C, exactly on the provisional cool slope
(0.12 °C per level). `heatLevelL` gives the current level directly, so after
cutover the hub does not need to derive it from water temperature.

## Implications for the hub program
- Cutover is: stop `dac.service`, listen on `dac.sock`, poll `14` once a
  second, send `11/12` + `9/10` for temperature. Revert is `systemctl start
  dac.service`.
- A crash or restart of our program leaves the bed as it was; frank keeps the
  set level and timer. The program must re-read state with `14` on reconnect,
  not re-send defaults.
- `dac` also serves `capybara-dac` for Capybara (audio, cloud agent). Stopping
  `dac` cuts that too; its effect on Capybara is not yet checked.
