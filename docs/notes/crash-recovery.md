# Crash recovery (PRD 5.10): what comes back after a kill or a reboot

Checked from the code on 2026-12-11, with unit tests. Nothing here has run
on the real bed yet; the test plan at the end is for that.

Two cases differ throughout:

- **Kill** (crash, `kill -9`, update restart). Same boot. systemd starts the
  hub again 3 s later (`tools/hub/boot/bedussi-hub.service`: `Restart=always`,
  `RestartSec=3`); after 5 starts in 2 minutes, a minute later ("A crash
  loop" below). `frank` keeps both sides as they were and reconnects when
  the hub listens again (`captures/2026-12-08/cutover/FINDINGS.md`, result 3).
- **Reboot** of the Pod. `frank` restarts too. What it does with the sides
  after a boot (on or off, which level) is **not known yet**. For about 25 s
  it reports `heatLevelL/R = null`.

The hub tells the two apart by the Linux boot id
(`/proc/sys/kernel/random/boot_id`), saved with the night's progress.

## What is saved where

| What | File in `/persistent/bedussi` | Written |
|---|---|---|
| Profiles, alarms, time zone, taps, presets, daily prime, night start, a nap's end | `schedule.json` | on every change |
| Phases, levels, Cool fast, manual Off, warm-ups, handled and skipped alarms, active alarms, snoozes, pending commands, `watch`, `bedtime_sound`, last trusted tick, boot ID | `schedule-runtime.json` (`crates/bedussi-hub/src/schedule/runtime.rs`) | The scheduler saves changes after each tick. It also saves one-time alarms and tap cancellations before it sends commands. The API saves manual power, Cool fast and alarm changes before it replies. |
| Soundscape playing and its timer, whether the hub started it for a bedtime, volume | `speaker.json` | on change |
| Hub light level | `led-brightness` | on change |
| Clock floor | `clock` | hourly |

Not saved: the Base's target (`state.rs` `set_base_target`, memory only),
manual turn-on times for night start (`schedule.rs` `manual_on`), a preview.

## Item by item

| Item | Before this change | Now |
|---|---|---|
| Side on/off and level, kill | **Partial.** frank kept them, but the first tick re-applied the night's phase (`applied` was memory only, `schedule.rs:1417`), so a manual change made tonight was overwritten and a side switched off by hand mid-night was switched back on. Cool fast in progress ended at once. | **Restored.** Same boot and same night: the applied level comes back and the restart sends frank nothing (`runtime.rs` `restore`). A manual change holds; a side switched off by hand stays off. Test: `a_restart_mid_night_sends_nothing_and_keeps_a_manual_change`. |
| Side on/off and level, reboot | Phase re-applied. | The hub applies the current phase again except on a side that the user switched off for the night. It also restores naps and Cool fast. See `off_survives_a_restart_and_reboot_without_muting_the_partner` and `cool_fast_and_a_nap_come_back_after_a_reboot`. |
| frank loses a side on its own (its service restarts, or anything else) | **Not noticed** until the next phase. | **Sent again** within about 35 s, see "Checking frank" below. |
| Schedule position | The hub saved only the temperature for each profile. | The hub saves both the phase and the temperature. For older files, it infers the phase at the last save. A new phase resets manual adjustments even at the same temperature. See `restart_respects_equal_level_boundaries_with_and_without_saved_phases`. |
| Cool fast | A restart ended cooling. | The hub restores the cooling deadline and the previous target. If cooling ended during downtime, the first tick resumes the active night or nap. See `cool_fast_carries_on_or_hands_back` and `cool_fast_restores_the_nap_after_a_restart_during_or_after_cooling`. |
| Alarm warm-up | Re-sent (harmless). | Not sent twice. Test: `a_warm_up_is_not_sent_twice`. |
| Alarms pending (not yet due) | **Restored** (from `schedule.json`). | Same. |
| Alarm due while the hub was down | The scheduler missed alarms during a restart. | At the first trusted tick, the hub looks back up to 30 minutes, even after a quiet night. Each missed alarm rings once for the rest of its original 30 minutes. See `a_quiet_night_recovers_once_even_if_the_first_boot_waits_for_time`. |
| Alarm ringing | **Lost**: frank finished its current 3-minute vibration and stopped; the sound stopped with the hub (systemd kills the unit's processes). | **Restored**: vibrates again at the first tick and the sound plays again (from the start, rising). Test: `a_ringing_alarm_rings_on_after_a_restart`, `a_ringing_alarms_sound_plays_again`. |
| Alarm snoozed | **Lost: never rang again.** A missed wake-up. | **Restored**. Test: `a_snoozed_alarm_rings_again_after_a_restart`. |
| Alarm stopped just before | n/a | Stays stopped. Test: `a_stopped_alarm_stays_stopped_after_a_restart`. |
| Nap | **Restored** (`napEndsAt` in `schedule.json`). | Same. |
| Base position | **Restored** in the sense that matters: the hub never moves the Base at start (moves come only from a bedtime or an alarm ending, `schedule.rs:973`, `1010`). It reads the position again from the Base's reports (`base.rs` `spawn_watch`). | Same. A bedtime move due while the hub was down is not replayed (on purpose: moving someone in bed late). |
| Speaker, bedtime sound | **Restored**: `speaker.json` keeps the soundscape and its timer; the watcher resumes it once the Base speaker is connected (`speaker.rs:538`, `880`). | Same. **Fixed:** with an alarm still ringing after a restart, that resume would have replaced the alarm's sound; now the soundscape waits and plays after the alarm (`speaker.rs:484` `park_for_alarm`). |
| Hub light | **Restored**: put back after frank's first status (`control.rs:326`). | Same. |
| Home Assistant | MQTT last will marks the hub offline while it is down (`mqtt.rs:344`). | Same. |

## Never switches off or changes a side at start

- No code path sends frank anything at start before the scheduler's first
  tick, 1 s after start (`main.rs:149`). The control thread only polls
  `DEVICE_STATUS` and puts back the light level (`control.rs:307-335`).
- At the first tick, an "off" is sent only for something that ended while the
  hub was down and that frank was already told to end by itself: a night
  that ended (with a restored level), a nap that ended (`schedule.rs:1501`),
  Cool fast outside a night. Each of those had a frank duration running out
  at the same time, so frank already switched the side off. A profile
  outside its night, Away or paused sends nothing (`run_nights` only acts on
  a change from the restored level, `schedule.rs:1417`). Test:
  `a_restart_never_switches_a_side_off` (every case, kill and reboot).
- Same boot, same night: nothing at all is sent unless a phase changed or
  something became due during the gap.
- After a reboot: the current phase is sent again, which can change a side
  (a manual level from earlier tonight is replaced by the phase's).

## The first seconds after start (control mode)

1. `serve` checks `systemctl is-active` for `dac.service` and `free-sleep`;
   if either runs, it stays in shadow mode (`main.rs:424`).
2. Database, NATS reader, `Scheduler::load`, then `restore_runtime`
   (`main.rs:481-490`; logged as `restored: ...`).
3. The control thread replaces `dac.sock` and waits for frank
   (`control.rs:248`). After a kill frank reconnects on its next retry,
   every 20-30 s. Until then every command is answered "frank is not
   connected" (`control.rs:268`).
4. 1 s: first scheduler tick. The clock guard decides whether schedules run
   (`clock.rs`). After a kill with NTP synced: trusted at once (the timesyncd
   marker in `/run` survives). After a kill without NTP (no internet):
   trusted at once on the RTC, if the boot was 5 minutes ago or more.
   After a reboot: until NTP syncs, or 5 minutes after the boot on the RTC
   alone. While not trusted, nothing scheduled runs (`hold`,
   `schedule.rs:1346`); alarms missed in the gap still ring at the first
   trusted tick (test `catch_up_waits_for_a_trusted_clock`).
5. Whatever the tick wants goes to frank; if frank is not connected yet the
   effect is kept and retried every 10 s (`schedule.rs:1326`, `main.rs:215-232`).
   Buzzes are retried for 2 minutes.
6. The scheduler does not wait for frank's first status to apply a phase.
   It reads frank's status for two things only: a tap's temperature step,
   and the check that frank still has what was applied ("Checking frank"),
   which sends nothing until frank is connected and has reported.

### frank's `heatLevel = null` after a reboot

For about 25 s after a boot frank reports `heatLevelL/R = null`. The parser
refused the whole status (`crates/frank-proto/src/status.rs`), so the hub
logged "unreadable status from frank" (`control.rs:382`), showed nothing
from frank, saw no taps and put back no light level until frank reported
numbers. **Fixed** in this change: `null` is read as an unknown current
level and the rest of the status is used (test
`a_null_level_at_boot_is_unknown`). It never affected the schedule, which
does not read the status to apply a phase, and the check below compares
the target level, not the current one.

## Checking frank still has what was applied (gaps 1 and 2)

`crates/bedussi-hub/src/schedule/watch.rs`. Unit-tested; not yet seen on the
real bed (test plan steps 11-12).

Per side, the scheduler remembers the last thing the schedule had frank do
and left on: the level (none for a nap, which keeps the side's level) and
the time frank was told to run until. That is set by every effect the
schedule sends (a phase, a warm-up, Cool fast, a nap, a hand-back) and
saved in `schedule-runtime.json` (`watch`). Every tick (1 s) it is compared
with frank's last `DEVICE_STATUS` (polled every second): `heatTime > 0` for
on, `tgHeatLevel` for the level. If frank reports the side off, or on at
another target level, for 20 s, the level and duration are sent again.

Rules, each with a test in `watch.rs` (`runtime.rs` for the restarts):

| Rule | How | Test |
|---|---|---|
| Never in shadow mode | The scheduler thread only runs in control mode, and the report is only given in control mode with frank connected (`api.rs` `frank_report`). No report, no comparison. | `frank_is_reported_to_the_schedule_only_when_it_can_be_trusted`, `nothing_is_compared_without_a_report` |
| A manual change holds | A level or power change from the app, Home Assistant or a tap (`manual`) ends the check on that side until the schedule next applies something there (the next phase, as before). A side switched off by hand stays off; a level set by hand stays. | `a_manual_change_holds`, `a_manual_change_still_holds_after_a_restart` |
| Only what the schedule switched on | A side the schedule switched off (night end, Away) or never touched is not checked: a report never makes the hub switch a side on that the schedule did not, or off at all. Pausing, deleting or moving a profile ends the check on its sides. | `a_side_the_schedule_left_off_is_never_switched_on`, `pausing_or_deleting_the_profile_ends_the_check` |
| Priming | Nothing is compared while frank reports `priming`; the 20 s start again when it ends. | `nothing_is_resent_while_priming` |
| Duration | The resend runs to the same end as the first send (night, nap or Cool fast end), not for the same length again, so frank still switches the side off on time if the hub stops. A minute before that end the check stops. | `a_side_frank_switched_off_is_switched_on_again`, `the_check_ends_with_the_night` |
| Unknown is not a difference | A side frank reports nothing for (`heatTime` or `tgHeatLevel` missing) is left alone. `heatLevel = null` after a boot does not matter: the current level is not compared. | `nothing_is_compared_without_a_report` |
| No tight loop | Nothing is compared for 15 s after a send. A difference must last 20 s. Then at most 3 resends per applied level, with 30 s, 2 min and 10 min waits after them (so at about 35 s, 1.5 min and 4 min). If frank still differs the hub logs that once and leaves the side until the schedule next changes it. The count starts again after frank has agreed for 10 minutes, so a frank that drops a side now and then is put right each time. | `resends_are_bounded_and_spaced_out`, `the_count_starts_again_once_frank_has_agreed_a_while`, `a_short_difference_is_not_resent` |
| A failed send is not a new level | A resend frank did not take goes through the usual 10 s retry and still counts once. | `a_resend_frank_missed_is_not_counted_as_a_new_level` |
| Clock | No check while the clock is not trusted (no tick). A clock jump moves the check's times with it. | `a_clock_jump_moves_the_check_with_it` |
| Restart | Same boot: the check comes back from the file, so a frank that restarts after a hub restart is still caught. Reboot: it comes back too, which is what sends a nap or Cool fast again; a night's phase is re-applied anyway. A file from before this change has no `watch`: no check until the next phase. | `frank_is_still_checked_after_a_restart`, `cool_fast_and_a_nap_come_back_after_a_reboot`, `a_runtime_file_from_before_the_check_still_loads` |

Log lines: `frank reports the left side off, the schedule applied on at
level -20; sending it again for N s (resend 1 of 3)` and `frank still
reports ... after 3 resends ...; leaving it until the schedule next changes
that side`.

What it does not do:

- **A manual change is not put back.** After a level or a switch-on by hand
  the hub checks nothing on that side, so if frank then restarts (or the
  Pod reboots, real-bed result 3) the side stays as frank left it, off,
  until the next phase. The hub does not record what was set by hand.
- It does not notice a side that is on at the right target level but not
  heating or cooling (a fault inside frank).
- It assumes frank reports the target level it was sent. That held for
  every level seen so far (-100, -20, -10, 27). If some level came back
  different, the hub would resend it 3 times and then stop.

## Gaps left (follow-ups)

1. ~~frank after a reboot is unknown.~~ **Answered** on the real bed
   (result 3 below): both sides off, target level 27. A running night gets
   its phase again; a nap or Cool fast is sent again by the check above.
   A side switched on by hand outside a night stays off (see "What it does
   not do").
2. ~~frank restarting on its own.~~ **Fixed** by the check above.
3. ~~Crash loop stops recovery.~~ **Fixed**, see "A crash loop" below.
4. ~~Clock without NTP after a kill.~~ **Fixed.** Rule 4 of `clock.rs`
   counted its 5 minutes from the process start, so on a hub without
   internet every restart held the schedule for 5 minutes. It now counts
   from the boot (`/proc/uptime`): a restart more than 5 minutes after the
   boot trusts the RTC at once. Tests:
   `a_restart_long_after_the_boot_does_not_wait_again`,
   `a_restart_soon_after_the_boot_waits_out_the_rest`.
5. The hub saves Stop and Snooze before it replies to the app.
   If frank misses the vibration stop, the hub retries for up to three minutes.
   Each retry restores any vibration for the other sleeper.
6. After a failed send the scheduler sleeps 9 s (`main.rs:230-232`), so at start,
   before frank reconnects, alarm sound and taps can lag by up to 9 s.
7. Night start's record of manual turn-ons is not saved (shadow-mode logging
   only).
8. A Base move running when the hub dies: whether the Base finishes it is
   not checked.

## A crash loop (gap 3)

`bedussi-hub.service` fails once it has started 5 times in 2 minutes
(`StartLimitBurst=5`), and its `OnFailure=` starts `bedussi-rollback.service`.

**What it did before.** This note first said the hub then stays down. It
did not: the rollback unit ended with `reset-failed` and `start` whether or
not it rolled anything back, and `reset-failed` clears the start counter. So
a crash loop ran on at one start every 3 s for good (16 starts in 50 s with
the shipped units and a binary that exits at once, systemd 252 in a
container). The limit limited nothing, and a retry waiting to happen could
start the hub again under `remove.sh` or `migrate.sh`.

**Now** the rollback unit runs `tools/hub/boot/bedussi-recover.sh`:

1. An update is unconfirmed and there is a previous binary: that binary
   takes the update back (`guard --now`, as before) and the hub starts at
   once. Unchanged, and the update guard's own rollback is untouched.
2. Otherwise it waits 60 s and then starts the hub again, if the unit is
   still failed. The hub gets 5 more starts; if they fail too, the same
   again, for as long as the crash loop lasts. So: bursts of 5 starts
   (about 12 s), a minute apart, and the hub is back within about a minute
   of the cause going away. An alarm that came due meanwhile rings late if
   that is within its 30 minutes (table above).
3. If the unit is no longer failed after the wait (the update guard rolled
   back and restarted it, `install.sh` restarted it, someone started or
   reset it by hand), it does nothing.

`remove.sh` and `migrate.sh` stop `bedussi-rollback.service` before the hub,
which cancels a waiting retry.

Why this and not something else:

- **Shell next to the units, not the hub binary.** The binary is what is
  crashing, and after a rollback or on a first install there is no previous
  one. The script needs only `sh`, `sleep` and `systemctl`.
- **The same `OnFailure=` unit, not a timer or `RestartSec` growth.** The
  rollback and the retry are then one sequence in one place: roll back
  first, retry only if there was nothing to roll back. A second unit or a
  timer would have to be kept from racing the rollback. (This systemd may
  be too old for `RestartSteps=`; not checked.)
- **A fixed minute, not a growing delay.** An alarm rings late only within
  its 30 minutes, so a long back-off costs wake-ups; 5 starts every 75 s
  cost next to nothing (`Nice=10`, `CPUQuota=20%`).
- **No safe mode and no rollback of a confirmed update.** A start that
  skips `schedule-runtime.json` or goes back to the previous binary after
  several failed bursts could bring a hub back from a crash with a lasting
  cause. Both guess at the cause, and going back restores the database
  backup, which drops what the newer version recorded. Left for the owner
  to decide.

Not covered: a hub that crashes slower than 5 times in 2 minutes never hits
the limit and restarts every 3 s plus its run time, as before. A start that
cannot happen at all because `/persistent/bedussi` did not mount is not a
failure of the unit and is not retried; `dac` then runs as stock
(`notes/storage.md`).

Checked with the shipped units and script under systemd 252 in a container,
with a stand-in binary (2026-12-11): crash loop, 60 s wait, 5 more starts,
60 s wait, then up once the stand-in stopped crashing; unconfirmed update
rolled back and up in the same second; stopping the rollback unit during
the wait leaves the hub down; a hub started by hand during the wait is left
alone. The script's branches, with the real binary doing the rollback:
`crates/bedussi-hub/tests/recover.rs`. Not yet run on the Pod, whose
systemd version is not known here.

## Real-bed results (2026-12-11)

Hub `0.2.0-dev.g27b4405`, control mode, Pod 4. Daytime (09:18-09:27 local), nobody in bed, so no night phase was running. Kill = `systemctl kill -s KILL bedussi-hub`; systemd restarts it 3 s later.

| # | Test | Result |
|---|---|---|
| 1 | Left side on by hand at -10, kill | **Pass.** Still on at -10 with frank's duration counting down; the hub sent frank nothing after the restart. |
| 7 | Cool fast 3 min on the left, kill after 4 s | **Pass.** `restored: Cool fast on Left`; still at -100 with the same end time. At its end (outside a night) the side went off, as designed. |
| 8 | Brown noise with a 30 min timer, kill | **Pass.** `speaker resumed brown-noise` within a few seconds, same stop time. |
| 4 | Test alarm (vibration + chimes) ringing, kill | **Pass.** `restored: alarm ... rings on`; vibration re-sent on both sides as soon as frank reconnected (two "could not reach frank; retrying" lines first) and chimes played again. Stop worked. |
| 5 | Snooze 2 min, kill | **Pass.** Rang again on time (2 s after `snoozedUntilMs`). |
| 6 | Pod reboot 70 s before an alarm | **Pass.** API back 42 s after `reboot`; frank connected 7 s and the clock trusted (NTP) 35 s after the hub started; the alarm rang at its time. |
| 3 | Pod reboot with the left side on by hand | **Finding.** After the boot frank reports **both sides off**, `targetLevel` 27 on both. The hub doesn't restore a manual "on" outside a night (by design it re-applies only a running night's phase), so the side stayed off. |
| 9 | Base, every kill | **Pass** for kills: no move. After the **reboot** the Base reported head 0.4, feet 0.3 and `isMoving` for ~20 s with no move command in the hub's log: the Base or Capybara doing that on reconnect, not the hub. |
| 10 | Never off | **Pass.** No side went off except Cool fast at its end and frank itself after the reboot. |

Not run: 2 (manual change mid-night), and kills during a real night phase. Unit tests cover them (`a_restart_mid_night_sends_nothing_and_keeps_a_manual_change`, `after_a_reboot_the_phase_is_applied_again`).

Cosmetic: `restored: alarm ... rings on` is logged twice (once per side).

Cleanup: the test alarm was removed from the profile (restored as it was), volume back to 55, both sides off, the test device revoked (its token returned 401 at once).

In short: kills, Cool fast, bedtime sound, a ringing and a snoozed alarm, and an alarm across a reboot all passed. After a Pod reboot frank comes back with **both sides off** (gap 1): a running night gets its phase again; a side switched on by hand outside a night stays off. Still to run: steps 1-2 during a real night.

## Test plan for the real bed (needs the owner's OK)

Do these on a night the owner agrees to, in control mode, with the log
followed (`journalctl -u bedussi-hub -f`) and frank's status in the app or
`GET /v1/state`. Write results under `captures/<date>/crash-recovery/`.

1. **Kill mid-night, steady phase.** At 01:00 in the Night phase: note both
   sides' target level and `heatTime`. `kill -9` the hub. Expect: back within
   ~5 s; `restored: ... keeps level` in the log; **no `sent 11/12/9/10`** lines;
   levels and `heatTime` unchanged (still counting down).
2. **Kill after a manual change.** Set one side 2 steps warmer in the app.
   Kill. Expect the manual level to stay until the next phase. Then switch a
   side off by hand and kill again: it must stay off.
3. **Reboot mid-night.** `reboot` at 01:30. Record, from frank's first
   statuses (the log and `/v1/state`), what frank does on its own after the
   boot: sides on or off, level, `heatTime`, how long `heatLevel` is null.
   Expect the hub back in ~1-2 min, the clock trusted after NTP, and the
   phase's level sent once. Gap 1 is answered by this.
4. **Kill while an alarm rings.** Set a one-off alarm 3 min ahead, with
   vibration and a sound. When it rings, kill the hub. Expect vibration and
   sound back within a few seconds of the restart, and Stop still working.
5. **Kill while snoozed.** Snooze it for 2 minutes, kill. Expect it to ring
   again on time.
6. **Alarm during a reboot.** Set an alarm 1 min ahead and reboot at once.
   Expect it to ring as soon as the clock is trusted, then end at its usual
   30 minutes.
7. **Cool fast.** Start Cool fast for 10 minutes, kill after 2: it carries
   on and hands back at its end. Kill again during a second Cool fast and
   keep the hub down past its end (`systemctl stop`, then start): it hands
   back at once.
8. **Bedtime sound.** Play a soundscape with a 30-minute timer, kill: it
   comes back with the rest of its timer.
9. **Base.** Kill while the Base is still; it must not move at start.
10. **Never off.** Over all of the above, no side switches off that was on,
    except at its scheduled end.
11. **frank restarts mid-night.** In a night phase, restart frank's service
    (`systemctl restart frank`, or whatever unit runs it). Record what frank
    reports after it reconnects. Expect, about 20-35 s after its first
    status: `frank reports the ... side off, the schedule applied on at
    level N; sending it again ... (resend 1 of 3)`, then the side on at the
    phase's level with `heatTime` running to the night's end, and no further
    resend. Then set a level by hand, restart frank again: expect **no**
    resend (the side stays as frank left it until the next phase).
12. **Reboot during Cool fast and during a nap.** Start Cool fast for
    10 minutes, `reboot`. Expect it sent again once frank has reported, at
    the lowest level, to the same end. Same with a 20-minute nap (the side
    comes back on; note at which level, frank's own 27 or the one before).
    Over both, watch that a resend never comes during priming and never
    more than 3 times.
