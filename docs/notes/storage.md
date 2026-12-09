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
