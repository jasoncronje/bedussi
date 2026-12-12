# Proposal: moving free-sleep users to Bedussi

Status: scoping, written 2026-12-10. The owner chose to build the migration now rather than after v1. Built since: tasks 3, 4, 6, 8, 10 and 11 (`tools/hub/migrate.sh` with `--undo`, `bedussi-hub import-free-sleep`, the installer on hubs without the RAM overlay, and [the guide](../migrating-from-free-sleep.md)); tested on the owner's Pod 4 on 2026-12-10: task 5 (the refusals, with an enabled dummy `free-sleep.service`), and `migrate.sh` and `--undo` twice against a RAM-only stand-in for free-sleep that served frank's socket with `dac` masked (this found and fixed C3, the installer lifting free-sleep's `dac` mask before the switch). Task 7 too, the same day: the hub booted with the overlay switched off (`/etc/eight-ram-overlay.off`), Bedussi came up in control mode with its data, `install.sh --dev` ran on it, and after switching the overlay back on everything was still there. Still to test: 12. Earlier: tasks 3 and 4 (the hub stays in shadow mode, and `install.sh`, `takeover.sh` and `restore.sh` refuse, while `free-sleep.service` is running or enabled). The owner decided not to ask the free-sleep community for an inventory; open questions get settled from free-sleep's source, or by installing free-sleep on our own hub temporarily if absolutely required.

**Question:** what does it take for someone already running [free-sleep](https://github.com/throwaway31265/free-sleep) to switch to Bedussi: only documentation, or code too?

**Short answer:** more than documentation. Today, Bedussi's installer can leave two programs serving `dac.sock` on a free-sleep hub, and it may fail outright if the hub's firmware lacks the RAM overlay that `persist_hub` expects. So the minimum safe step is a guide **plus** a preflight that detects free-sleep and refuses to go on. A full `migrate` command with settings import waits until after v1, because supporting other people's setups is deferred ([DEFERRED.md](../DEFERRED.md), "Support for other Pod models and other people's setups"; [PRD §2](../PRD.md#2-who-it-is-for), [§4](../PRD.md#4-not-in-v1)).

Sources: free-sleep at commit `e517213` (the same commit [RESEARCH.md](../RESEARCH.md) read), cloned read-only. Citations are `file:line` in that commit. Bedussi citations are `file:line` in this repo.

## 0. Checking the team's notes

| Note | Verdict |
|---|---|
| free-sleep uses the same root method (its README ~line 53, root-pod4.md ~line 8) | **True, wrong citations.** free-sleep's README.md:53 is a warning about blocked devices. The root method is `INSTALLATION.md:88-169`. free-sleep has no `root-pod4.md`: that file is Bedussi's own `docs/runbooks/root-pod4.md`, which credits free-sleep at line 5. |
| A free-sleep hub already has SSH on 8822 | **Only if the user ran the optional step 18** (`INSTALLATION.md:255-260`, `scripts/setup_ssh.sh`). It also differs from ours (see C5). |
| free-sleep disables `dac` and `frankenfirmware` (root-pod4.md ~line 264) | **True.** The masks are at free-sleep `INSTALLATION.md:165,168`. Bedussi's note about them is `docs/runbooks/root-pod4.md:256`. |
| So: stop free-sleep, re-enable Eight Sleep's stack, then install Bedussi | **Not quite.** Going back through shadow mode needs Eight Sleep's cloud, account and app, which a free-sleep user may no longer have. Going from free-sleep straight to control mode is simpler (section 5). |
| free-sleep also supports Pod 3 and Pod 5 | **True** (`README.md:28-33`, `INSTALLATION.md:3-20`). Bedussi has tested neither (`docs/compatibility.md:19,21`). |

## 1. What free-sleep changes on the hub

Survives reboot means it lands on the eMMC root or `/persistent`, as long as that hub has no RAM overlay (see C1).

### Manual steps from the install guide

| Change | Where | Survives reboot | Notes |
|---|---|---|---|
| Root and rewt passwords set | `INSTALLATION.md:126-131` | yes | Same as Bedussi's root step 11 |
| **Masked:** `swupdate-progress swupdate defibrillator eight-kernel telegraf vector frankenfirmware dac swupdate.socket` | `INSTALLATION.md:165,168` | yes | Bedussi masks only the first five plus `swupdate.socket` (`docs/runbooks/root-pod4.md:249-250`) |
| Wi-Fi keyfile, and optionally its `uuid=` replaced with a fixed value "to take the Pod out of setup state" | `INSTALLATION.md:182,185` | yes (`/persistent/system-connections`) | The fixed UUID may confuse Eight Sleep's Capybara if the stock stack comes back. Unverified. |

### `scripts/install.sh` (run as root with `curl | bash` from `main`, `INSTALLATION.md:196`)

| Change | Where |
|---|---|
| Code in `/home/dac/free-sleep`, owned by user `dac` (Eight Sleep's own `dac` app user) | `install.sh:9-11,41-45` |
| Volta and Node 24.11.0 in `/home/dac/.volta`; `/home/dac/.profile` edited | `install.sh:57-75` |
| Data folder `/persistent/free-sleep-data/` (`lowdb/`, `logs/`, `free-sleep.db`, `dac_sock_path.txt`), mode 770, setgid | `install.sh:79-80,82-100,127-129`; `server/.env.pod` |
| `chown -R dac:dac /persistent/deviceinfo/` and `/deviceinfo/` (where `dac.sock` lives) | `install.sh:118-124` |
| `free-sleep.service`: Node server as `dac`, `Restart=always`, enabled | `install.sh:200-227` |
| `free-sleep-update.service` (oneshot, root) plus drop-in `free-sleep-update.service.d/sqlite-maintenance.conf` | `install.sh:242-260,307-312` |
| `/persistent/free-sleep-maintenance/` (update wrapper, SQLite backup script) | `install.sh:300-306` |
| System clock set from `http://google.com`'s `Date:` header | `install.sh:266-267` |
| `/etc/sudoers.d/dac`: passwordless `reboot`, starting the updater, and running `enable_biometrics.sh` | `install.sh:276-323` |
| Aliases `fs-debug`, `fs-restart`, `fs-reset`, `fs-reset-db`, `fs-update`, `fs-dev-server` in `/home/root/.profile` | `add_shortcuts.sh:3-17` |

### Optional scripts

| Change | Where |
|---|---|
| **SSH:** replaces `/etc/ssh/sshd_config` and `/etc/ssh/ssh_config`, **`PasswordAuthentication yes`**, deletes `/etc/ssh/authorized_keys`, keys in `/home/root/ssh/authorized_keys`, adds and enables its own **`sshd.service`** on 8822 | `setup_ssh.sh:14-55,63-88` |
| **Firewall:** iptables DROP on INPUT and OUTPUT except RFC 1918, loopback, NTP and six Sentry IPs; ip6tables allows only `fe80::/10`, `fd00::/8` and NTP; saved to `/etc/iptables/iptables.rules` and `ip6tables.rules`; replaces `/etc/systemd/timesyncd.conf` | `block_internet_access.sh:23-95` |
| Unblock flushes **IPv4 only**, leaving the IPv6 DROP rules and the saved files | `unblock_internet_access.sh:5-8` |
| **Biometrics:** copies CPython's `Lib/` into the system `/usr/lib*/python3.x` (no overwrite), a venv in `/home/dac/venv`, and `free-sleep-stream.service` as `dac` | `setup_python.sh:18-81`, `enable_biometrics.sh:49-54`, `setup_streamer_service.sh:7-29` |

### What the running server does

| Behaviour | Where |
|---|---|
| HTTP on port **3000**, no authentication | `server/src/server.ts:20,113` |
| Serves `dac.sock`: **unlinks whatever is at the path, then listens**, every time it starts | `server/src/8sleep/unixSocketServer.ts:49-68` |
| Socket path from `dac_sock_path.txt`, else the Pod 3 path `/deviceinfo/dac.sock` | `server/src/config.ts:8,30-40,62-77` |
| **Reboots the hub daily** (on by default), an hour before priming | `server/src/db/settings.ts:47`, `jobs/primeScheduler.ts:22-32`, `jobs/reboot.ts:6` |
| Updates itself from GitHub `main` on request; `update.sh` unblocks the internet, reinstalls, blocks again | `jobs/update.ts:6`, `scripts/update.sh:46-77` |
| Biometrics read NATS on `127.0.0.1:4222` where it runs, else RAW files | `biometrics/load_raw_files.py:44,250-258` |

Nothing in cron. No DNS blocking. No change to users other than passwords and sudoers. No firmware or STM32 change.

## 2. Collisions with Bedussi

Worst first.

| # | Collision | free-sleep | Bedussi | Effect |
|---|---|---|---|---|
| **C1** | **RAM overlay assumed.** Bedussi was built on firmware 4.0.28, where `/` and `/persistent` are RAM overlays. free-sleep writes straight to `/etc` and `/persistent`, so its install only survives reboot on firmware **without** the overlay. free-sleep users block updates early, so many are likely on older firmware. | `install.sh:200-224` | `docs/notes/storage.md:5-24`; `tools/hub/boot/persistent-bedussi.mount:3-4`, `bedussi-dir.service:3-4` (`ConditionPathIsMountPoint=/overlay/lower/persistent`); `tools/hub/_hub.sh:47-56` | On a hub without the overlay the mount is skipped, `mountpoint -q /persistent/bedussi` fails under `set -e`, and **`install.sh` stops**. `takeover.sh:13` refuses as well. A code change is needed, not just docs. **Unverified:** no one has looked at a free-sleep Pod 4. |
| **C2** | **Two `dac.sock` servers.** Bedussi's control mode checks only `dac.service` and knows nothing of `free-sleep.service`. `takeover.sh` stops only `dac`. Whichever server starts last unlinks the other's socket, and frank follows it. free-sleep restarts itself (`Restart=always`) and reboots the hub daily. | `unixSocketServer.ts:51-55`, `install.sh:213` | `crates/bedussi-hub/src/main.rs:389-392`, `control.rs:389-394`, `tools/hub/takeover.sh:16-17` | Two controllers fighting over the bed: schedules and alarms from both, or from whichever won last. **Safety issue.** |
| **C3** | **`persist_hub` unmasks `dac`.** On every install, Bedussi deletes `/etc/systemd/system/dac.service` if it points to `/dev/null`, which is exactly free-sleep's mask. In shadow mode the drop-in then lets `dac` start at the next boot, next to free-sleep. | `INSTALLATION.md:168` | `tools/hub/_hub.sh:44-45`, `tools/hub/boot/dac.service.d/bedussi.conf:8` | Same as C2, with Eight Sleep's `dac` as the third party. `restore.sh:11-13` also unmasks and starts `dac` with no check for free-sleep. |
| **C4** | **`frankenfirmware` masked.** On our Pod 4, frank runs as the process `frankenfirmware` (`captures/2026-12-08/frank/FINDINGS.md:3`, `docs/RESEARCH.md:17`). free-sleep masks a unit with that name, yet its own debug script checks for a unit called `frank` (`scripts/debug.sh:155`). | `INSTALLATION.md:165,168` | Control mode needs frank to connect (`takeover.sh:18-21`); shadow mode needs frank's NATS messages (`bedussi-hub.service:6-7`) | **Unresolved.** Which unit runs frank on a free-sleep Pod 4, and whether a migration must unmask `frankenfirmware`, needs a look at a real free-sleep hub. |
| **C5** | **SSH differs.** free-sleep adds its own `sshd.service` (Bedussi's guide warns this fights `sshd.socket` for 8822), turns password login on, and the key is the user's own, not `~/.ssh/bedussi_pod`. | `setup_ssh.sh:31,63-88` | `docs/runbooks/root-pod4.md:291-294`; `tools/hub/_hub.sh:5,7` | Works as is if the user sets `KEY=` to their key. The guide should tell them so, and suggest turning password login off. Users who skipped step 18 have no SSH and must add keys over the console or through free-sleep. |
| **C6** | **Firewall.** OUTPUT is DROP except RFC 1918, so multicast (`224.0.0.251`, `ff02::fb`) is dropped. | `block_internet_access.sh:40-49,75-76,83-94` | Bonjour is a v1 requirement (`docs/PRD.md:151`); the hub advertises since 2026-12-11 (`docs/API.md`, Discovery), the apps don't browse yet | Bonjour discovery fails on these hubs: the hub's announcements and answers are dropped. Pairing by QR and the HTTPS API on 8790 from the LAN work. Restoring the stock stack also fails, because Eight Sleep's software needs the internet. |
| **C7** | **Firmware and model.** Bedussi is tested only on a Pod 4 with firmware 4.0.28 and the default socket path. free-sleep users include Pod 3 (`/deviceinfo/dac.sock`, i.MX UARTs, probably no NATS) and Pod 5. | `README.md:28-33`, `config.ts:34-39` | `docs/compatibility.md:19-24`; `main.rs:59` (`--socket` default), `bedussi-hub.service:16` (not passed) | Pod 3: control mode would wait on the wrong socket, and shadow mode would have no NATS. Out of scope for v1. |
| C8 | **Ownership of `/persistent/deviceinfo`** changed to `dac`. | `install.sh:118-124` | Bedussi runs as root | No effect on Bedussi. Leave it. |
| C9 | **Daily reboot and leftover timers.** If free-sleep is stopped but not disabled, its daily reboot and self-update come back after the next boot. | `settings.ts:47`, `update.ts:6` | — | Disabling `free-sleep`, `free-sleep-stream` and `free-sleep-update` covers it. |
| C10 | **Ports.** free-sleep 3000, Bedussi 8790. | `server.ts:20` | `bedussi-hub.service:16` | No clash. |

## 3. Data worth carrying over

free-sleep keeps settings and schedules in two LowDB JSON files and biometrics in SQLite, all under `/persistent/free-sleep-data/`.

| free-sleep data | Where | Bedussi equivalent | Worth it? |
|---|---|---|---|
| **Alarms:** per side, per weekday: time, enabled, intensity 1–100, pattern `double`/`rise`, duration, wake temperature | `schedulesSchema.ts:13-28,37` | `Alarm` (`crates/bedussi-hub/src/schedule.rs:104-130`): time, weekdays, intensity, pattern, `thermalWakeLevel`. Group identical weekdays into one alarm. | **Yes.** Maps closely. Duration has no field yet (keep it in `extra`). |
| **Temperature schedules:** per side, per weekday, any number of `HH:mm → °F` points (55–110), plus power on/off times | `schedulesSchema.ts:10,32-44` | One `NightPlan` per profile: bedtime and three phase levels (`schedule.rs:56-70`), not per weekday | **Partly.** A free-form curve doesn't fit three phases. Best effort: bedtime = power-on time, bedtime/night/dawn levels = first, middle and last point, converted with free-sleep's own formula `level = (°F − 82.5) / 27.5 × 100` (`updateDeviceStatus.ts:12-13`), divided by 10 for Bedussi's −10..+10 (**check the scale before building**). Show the result for the user to confirm. Days that differ get one plan, reported as a loss. |
| Side names, away mode | `settingsSchema.ts:29-31` | `Profile.name`, `isAway` | Yes, trivial. |
| Time zone | `settingsSchema.ts:52` | `setTimeZone` (`docs/API.md:216`) | Yes. Nothing is scheduled without it. |
| Daily prime (enabled, time) | `settingsSchema.ts:55-58` | `setDailyPrime` (`docs/API.md:222`) | Yes. |
| Tap gestures (double/triple/quad → temperature step, or snooze/dismiss) | `settingsSchema.ts:9-27,43-47` | Tap settings (`crates/bedussi-hub/src/taps.rs`, [TAPS.md](../TAPS.md)) | Yes, imported. °F amounts round to Bedussi's 2.75 °F steps (at least one); alarm taps map to stop/snooze, which free-sleep's `frankenMonitor.ts` skips. |
| Schedule overrides, °C/°F, daily reboot | `settingsSchema.ts:32-42,59-60` | — | No. Short-lived or not applicable. |
| Vitals (5-minute heart rate, HRV, breathing), sleep records (in/out, exits), movement | `server/prisma/schema.prisma:13-48` | Hub sessions and 10 s vitals (`docs/API.md:84-85`), or the "imported nights" store used for Eight Sleep history (`docs/IMPORT.md`, `POST /v1/imports/eight-sleep`, `docs/API.md:91`) | **Later, maybe.** Different algorithms, both uncalibrated, and only heart rate validated (free-sleep `README.md:65`). The imported-nights store could take them with a "free-sleep" label. Low value for v1. |

## 4. Going back to free-sleep

Possible, as long as the migration **disables** free-sleep and never deletes it:

- Keep `/home/dac/free-sleep`, `/home/dac/.volta`, `/persistent/free-sleep-data` and the unit files. Disable `free-sleep`, `free-sleep-stream` and `free-sleep-update` (stop them, don't mask them).
- Record what was changed (units disabled or unmasked, `dac` and `frankenfirmware` state) in `/persistent/bedussi/migrated-from-free-sleep.json` on the card.
- To go back: `tools/hub/remove.sh` (but **not** its `restore.sh` step, which starts `dac`: `remove.sh:6`), then re-apply free-sleep's masks from the record and `systemctl enable --now free-sleep` (and `free-sleep-stream` if it was on). frank reconnects to whichever server listens, as it did in the cutover probe (`docs/PRD.md:215`).
- Without the record, the user can still go back by hand: free-sleep's mask line (`INSTALLATION.md:168`), then `fs-restart`.
- Firewall rules are left alone either way.
- Last resort, as for any Bedussi user: firmware reset (`docs/runbooks/root-pod4.md:340-355`), then root again and reinstall free-sleep.

On a hub with the RAM overlay, anything the migration writes outside the card or the eMMC root is gone at reboot (C1). The record must go to the card.

## 5. Options

The suggested path in every option skips shadow mode. A free-sleep user is leaving free-sleep, not Eight Sleep. Restoring `dac` would hand the bed to Eight Sleep's cloud and app, which they may not have any more (C6), and puts a second `dac.sock` server on the hub (C3). Instead: stop free-sleep, install Bedussi, take over at once. The bed holds its state while nothing serves `dac.sock` (`docs/PRD.md:215`). Shadow mode stays available to anyone who still has the Eight Sleep app.

Agent time is from this machine's past sessions (`agent-eta`; P50 typical, P90 slow). At-the-bed time is separate.

| | (a) Guide only | (b) Guide + detection and preflight | (c) `migrate` command |
|---|---|---|---|
| **What** | `docs/migrating-from-free-sleep.md`: inventory, disable free-sleep, unmask what frank needs, install with `KEY=`, take over, way back | (a), plus: `install.sh`, `takeover.sh`, `restore.sh` and the hub refuse while free-sleep is enabled or active, and point to the guide. The hub also stays in shadow mode if `free-sleep.service` is active (as `main.rs:389-392` does for `dac`). C1 fixed: install works without the RAM overlay. | (b), plus `tools/hub/migrate.sh`: inventory, disable free-sleep, record state on the card, install, take over, optional import of settings and alarms, and `migrate.sh --undo` |
| **Code** | none | ~4 shell scripts, one small Rust guard, `persist_hub` branch for non-overlay hubs | (b) + a script, a LowDB → Bedussi converter (Rust in `bedussi-hub` or Python on the Mac), tests on sample JSON |
| **Agent effort** | 30–60 tool calls: P50 8 min, P90 20 min | 60–120 calls: P50 18 min, P90 35 min | 200–400 calls: P50 50 min, P90 1.9 h (extrapolated, few past sessions this size) |
| **Risk to a Pod** | **High.** Running today's `install.sh` on a free-sleep hub can leave two controllers on the bed (C2, C3), or stop half-way (C1). Docs alone can't stop a user from skipping a step. | **Low.** Refusing is safe, and the non-overlay branch only touches Bedussi's own folder and units. | **Medium.** Disabling and unmasking units on hardware we've never seen. Reversible if the record is written first. |
| **Testing at the bed** | A volunteer follows the guide on a real free-sleep Pod 4 | (b)'s refusals can be tested on the owner's hub by writing a fake `free-sleep.service`. The non-overlay branch needs a hub without the overlay (a volunteer, or the overlay kill switch on the owner's hub, `docs/notes/storage.md:21`). | All of (b), plus a full migrate, a night on Bedussi, and `--undo` back to a working free-sleep, on a real free-sleep Pod 4 |

Testing on the owner's own Pod can't stand in for a free-sleep hub: with the RAM overlay on, a free-sleep install there is gone at the first reboot.

## 6. Recommendation

- **v1: (b) without import.** Detection and refusal are about safety for the one bed v1 targets as much as for newcomers: today nothing stops a second `dac.sock` server. The guide is cheap, and it is labelled untested until someone with a free-sleep hub has followed it. This doesn't break PRD §2 or DEFERRED.md, because it supports nobody's setup. It only refuses to harm one.
- **Before writing any of it, get one free-sleep hub's inventory** (C1 and C4). `tools/capture/inventory.sh` is already read-only (`tools/capture/inventory.sh:3,19`) and lists units and mounts. Ask one free-sleep Pod 4 user to run it and share the output, with addresses removed.
- **After v1** (its 14-night success criteria passed, per DEFERRED.md's unblock rule): (c), with settings and alarm import first and biometrics last, if at all. Pod 3 and Pod 5 stay under DEFERRED.md's "other Pod models" entry.

## 7. Proposed tasks

For PM to turn into Todoist tasks. Sizes are agent tool calls.

| # | Title | Type | Size | @at-the-bed |
|---|---|---|---|---|
| 1 | Ask a free-sleep Pod 4 user for an `inventory.sh` run (units, mounts, firmware, which unit runs frank) | research | S (≤20) | yes (theirs) |
| 2 | Decide: does Bedussi do anything for free-sleep users in v1? (this proposal) | decision | — | no |
| 3 | Hub: stay in shadow mode while `free-sleep.service` is active, as for `dac` | feature | S (20–40) | no |
| 4 | Installer: detect free-sleep in `install.sh`, `takeover.sh`, `restore.sh`; refuse and point to the guide | feature | S (30–60) | no |
| 5 | Test refusals on the owner's hub with a fake `free-sleep.service`, then remove it | test | S | yes |
| 6 | `persist_hub` on firmware without the RAM overlay (after task 1 confirms) | feature | M (60–120) | no |
| 7 | Test install on a hub without the RAM overlay | test | S | yes |
| 8 | Write `docs/migrating-from-free-sleep.md`, labelled untested; link it from `install.md`, `compatibility.md` and the README credits | docs | S (30–60) | no |
| 9 | Volunteer follows the guide on a free-sleep Pod 4 and reports | test | S | yes (theirs) |
| 10 | *(after v1)* `tools/hub/migrate.sh` with a state record on the card and `--undo` | feature | L (120–200) | no |
| 11 | *(after v1)* Import free-sleep settings, alarms and schedules (LowDB → profiles), with a preview to confirm | feature | M (80–160) | no |
| 12 | *(after v1)* Full migrate, one night on Bedussi and `--undo`, on a real free-sleep Pod 4 | test | M | yes |
| 13 | Import free-sleep vitals and sleep records: done 2026-12-10, into the hub's sessions (`source` `free-sleep`) and `imported_vitals`, not imported nights (those are per profile; free-sleep's are per side) | feature | M | no |
| 14 | Allow multicast through a free-sleep firewall, now that the hub advertises over Bonjour (C6) | docs | S | no |

## 8. Open questions for the owner

1. **v1 or not?** Is a free-sleep detection guard plus an untested guide in v1 scope, or does all of this wait for DEFERRED.md's "other people's setups"?
2. **Shadow mode:** fine to skip it for free-sleep users and take over directly, or should every new user pass through it?
3. **Asking the community:** OK to ask a free-sleep user (Discord or an issue) for an inventory run? That is the only way to settle C1 and C4. It's outward-facing, so it's your call.
