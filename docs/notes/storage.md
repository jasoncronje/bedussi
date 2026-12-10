# Hub storage: what survives a reboot, and how much fits

Findings from 2026-12-09, before building SQLite storage (PRD 5.8).

## The RAM overlay

The Pod 4 image boots through `/sbin/eight-ram-overlay-init` (Eight Sleep's
DEV-2887 "RAM overlay" option). `/` and `/persistent` are overlayfs mounts
whose upper layers share one 200 MB tmpfs (`/overlay/rw`). Writes to either
land in RAM and are **gone at reboot**.

- Lower layers: `/overlay/lower/root` (mmcblk0p5, ext4, read-only, the A
  rootfs) and `/overlay/lower/persistent` (mmcblk0p8, 2 GB ext4, mounted rw,
  838 MB free).
- `/usr/sbin/eight-ram-overlay-sync` copies a fixed list of Capybara configs
  and NetworkManager keyfiles from `/persistent` down to p8 when they change.
  Nothing of Bedussi's is on that list.
- `/persistent/tracks` is bind-mounted from `/overlay/lower/persistent/tracks`
  (`persistent-tracks.mount`), so Capybara's ~1 GB of audio tracks live on the
  card, not in RAM. Same trick available to us.
- Kill switch: `/etc/eight-ram-overlay.off` on the eMMC root, or
  `eight.ramoverlay=0` on the kernel command line.
- The root runbook's SSH setup (sshd_config, authorized_keys) was written to
  the eMMC root with a one-time rw remount, so SSH on 8822 survives.

**What this means today:** everything `tools/hub/install.sh` and
`takeover.sh` write is in RAM: `/persistent/bedussi` (binary, TLS identity,
paired devices, profiles, mode, codes) and `/etc/systemd/system/bedussi-hub.service`
plus the `dac.service` mask. A reboot brings back stock Eight Sleep with no
trace of Bedussi; phones must pair again after a reinstall.

## Raw sensor data rate

From the 161 s night capture (`captures/2026-12-08/night`), CBOR bytes:

| Subject | per second | per day |
|---|---|---|
| `rawmem.sens.piezo` | 4.1 KB | ~350 MB |
| `rawmem.sens.lps` | 3.3 KB | ~285 MB |
| `rawmem.sens.capsense` | 0.2 KB | ~17 MB |
| everything else | <0.1 KB | ~1 MB |

About 650 MB a day, ~19 GB for 30 days, against 838 MB free on p8. The PRD's
"raw 30-day window" cannot be full-rate raw on the hub.

## Fix: Bedussi on the card (2026-12-09)

`tools/hub/install.sh` now runs `persist_hub` (`tools/hub/_hub.sh`):

- `/persistent/bedussi` is bind-mounted from `/overlay/lower/persistent/bedussi`
  on mmcblk0p8 (`persistent-bedussi.mount`, with `bedussi-dir.service` making
  the folder), the way Eight Sleep keeps `/persistent/tracks` on the card.
- The units in `tools/hub/boot` are written to the eMMC root
  (`/overlay/lower/root/etc/systemd/system`, mmcblk0p5 unlocked with
  `blockdev --setrw` and a rw remount only while copying, only when they
  differ) and to the live `/etc`.
- Control mode survives a reboot without a mask: the `dac.service.d/bedussi.conf`
  drop-in has `ExecCondition` that skips dac while `/persistent/bedussi/mode` is
  `control`. If the card folder is missing, dac runs as stock.
- An Eight Sleep update that switches to the B rootfs drops the units: the
  hub comes back stock, with Bedussi's folder still on the card.
- `tools/hub/remove.sh` removes the units from both places.

## Metrics storage: two modes (decided 2026-12-09)

- **Basic, on the hub:** SQLite on the card. Built 2026-12-09:
  presence's 10-second buckets per side, about 2 MB a day, kept for 30
  days and written once a minute (`crates/bedussi-hub/src/store.rs`,
  `GET /v1/export`). Enough to re-run presence calibration and sessions.
  Full-rate raw is not kept on the hub.
  Also built 2026-12-09: vitals (heart rate, breathing, HRV, each with a
  quality) per side per 10 s window with a pulse, computed on the hub from
  the raw piezo stream (`crates/vitals`, table `vitals`, pruned with the
  buckets), and closed sessions with their summaries (table `sessions`,
  kept forever). Vitals cost about 0.05 % of one hub core (Cortex-A53,
  measured 2026-12-09 by replaying an hour of the sweep capture on the hub
  with every window computed on both sides).
  Added 2026-12-10: free-sleep's health history, imported when a hub moves
  over, as sessions with `source` `free-sleep` and their readings in table
  `imported_vitals`, kept forever (docs/migrating-from-free-sleep.md).
- **Deep, optional:** a helper in a Docker container on the user's server
  pulls the full raw stream from the hub (`GET /v1/raw`) and stores all of it
  as hourly gzip files. Built: [logger/](../../logger/README.md).

## Building with SQLite

The hub binary links SQLite statically (rusqlite `bundled`). The Mac's clang
has no musl headers, so `build_hub` compiles C with `zig cc` through
`tools/hub/zigcc`. zig comes from PATH, else from nixpkgs (`nix build
nixpkgs#zig`): a brew install of zig was removed by nix-darwin's brew
cleanup minutes after it was installed.
