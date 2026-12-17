# Bedussi edge cases

This internal guide tracks the [release review](https://app.todoist.com/app/task/6j99jPXPfmfg6jwm) from December 13, 2026. Each scenario links to its task in [Bedussi](https://app.todoist.com/app/project/6j8Fm2gj3QCQH93m).

[Saturday alarm](#saturday-alarm) · [Cases with passing tests](#cases-with-passing-tests) · [Open cases](#open-cases) · [Tests on the bed](#tests-on-the-bed)

## Saturday alarm

Your bedtime routine runs Sunday through Thursday. You add a [one-time Saturday alarm](https://app.todoist.com/app/task/6j99m6QMx24WwF7m) for a flight. The alarm works independently of the routine.

| Local time | What happens with a 20-minute warm-up and a 30-minute shutoff delay |
|---|---|
| 6:40 AM | The hub tells the controller to warm your side for 50 minutes. Previously it requested 12 hours. |
| 7:00 AM | The alarm rings. You tap Stop. The alarm stops and the temperature timer continues. |
| 7:30 AM | The controller switches your side off even if the hub stopped after it sent the command. |

If the controller first accepts the command at 6:45 AM, it runs for 45 minutes. With a zero-minute delay, heating ends at 7:00 AM. Manual Off ends it early.

This example assumes that the bed has no active night or nap. See [schedule rules](API.md#schedules) for the other timers.

The regression tests use a simulated controller and clock. See `saturday_warmup_stops_after_the_alarm_even_if_the_hub_stops`, `standalone_warmup_uses_only_the_time_left_even_on_retry` and `standalone_warmup_keeps_its_deadline_across_a_restart`.

## Cases with passing tests

These tests cover the hub and the apps. The phone tests use simulated notification centers. The [device tests](#tests-on-the-bed) track physical behavior separately.

### Manual power and wake alarms

Manual Off skips existing alarms on that side for 12 hours or until the current night ends, whichever comes later. The next scheduled night runs as usual. The other sleeper keeps their alarm.

| Scenario | Expected result | Regression test |
|---|---|---|
| [Off before the morning alarm](https://app.todoist.com/app/task/6j99WVRhjM2XJ3MF) | For a running `both` profile, Left Off at 04:44 skips the 05:30 warm-up and alarm on both sides. | `left_off_before_a_shared_alarm_skips_both_sides` |
| [A phase starts after Off](https://app.todoist.com/app/task/6j99WVXRmR4PFq8m) | Night and Dawn leave that side off. | `a_bed_turned_off_stays_off_through_the_nights_next_phase` |
| [The hub restarts after Off](https://app.todoist.com/app/task/6j99m68QxhXf2gmm) | The cancellation survives a process restart and a Pod reboot. | `off_survives_a_restart_and_reboot_without_muting_the_partner` |
| [Off at 10:01 PM before an 11 AM alarm](https://app.todoist.com/app/task/6j99p89C3Wr5p4HF) | The scheduled night keeps the alarm quiet past the 12-hour mark. | `off_lasts_until_the_end_of_a_long_night` |
| [A new alarm after Off](https://app.todoist.com/app/task/6j99m69r6PMRXxrm) | The new alarm can ring even at the same time as a skipped alarm. | `off_skips_an_existing_wake_but_not_a_new_one` |
| [The app asks for the next alarm](https://app.todoist.com/app/task/6j99p8CCgmfv26xF) | The hub reports the next eligible alarm or snooze for each side. It returns null if none exists. | `api_snooze_and_next_alarm` |
| [On during a skipped warm-up](https://app.todoist.com/app/task/6j99p8M7mH9QrrXm) | That side resumes the remaining warm-up. The partner keeps the original timer. | `manual_on_resumes_only_that_sides_remaining_warmup` |
| [Off before a Base move](https://app.todoist.com/app/task/6j99m6gPchjxxqQF) | The hub cancels the bedtime move for that routine. An independent preset for the partner can still run. | `off_during_lead_in_cancels_only_that_profiles_base_move` |
| [Stop or Off during a sleep session](https://app.todoist.com/app/task/6j99mRR2m7qvppVm) | The hub sends a wake signal for the affected side. Snooze lets sleep continue. | `stops_and_power_off_are_wake_signals` |

### Ringing, snoozing and recovery

| Scenario | Expected result | Regression test |
|---|---|---|
| [Off while an alarm rings](https://app.todoist.com/app/task/6j99p7hg9MR3MFqF) | Vibration stops on that side. The speaker continues if the partner still needs it. | `off_cancels_only_the_selected_side_of_an_active_wake` |
| [Off during a snooze](https://app.todoist.com/app/task/6j99p7qHfQgHxpfm) | The canceled side stays quiet after a restart. The partner keeps the snooze. | `a_one_time_snooze_keeps_only_the_side_that_is_still_on` |
| [A profile or alarm changes during a snooze](https://app.todoist.com/app/task/6j99p7x8Pcv8cxqm) | Away, pause, deletion, a side change or a disabled alarm cancels the obsolete snooze. | `a_snooze_does_not_follow_a_removed_or_inactive_owner` |
| [A restart spans 7:00 AM](https://app.todoist.com/app/task/6j99m65XmhRCHghm) | The hub recovers a missed alarm once for the rest of its 30 minutes. A dismissed alarm stays silent. | `a_quiet_night_recovers_once_even_if_the_first_boot_waits_for_time` |
| [The controller accepts Off on one side](https://app.todoist.com/app/task/6j99m6J6gGHgqpMm) | The side that failed keeps its alarm. | `only_a_successful_off_cancels_that_sides_wake_across_restart` |
| [Off after a failed temperature command](https://app.todoist.com/app/task/6j99p8Qg9Xvc63Qm) | The old command cannot turn the side back on, even after a restart. | `off_discards_a_queued_temperature_retry_even_after_a_restart` |
| [Stop or Snooze after a failed vibration](https://app.todoist.com/app/task/6j99p8Xr3HP7j62F) | The hub drops the old vibration. Snooze starts a new one at the requested time. | `snooze_drops_a_failed_buzz_until_the_new_wake` |
| [A double tap as vibration renews](https://app.todoist.com/app/task/6j99p8hmpGR9X4Qm) | Stop cancels the queued vibration. The other side keeps ringing. | `a_stop_tap_at_renewal_drops_retries_and_the_new_buzz` |
| [A vibration fails just before the alarm ends](https://app.todoist.com/app/task/6j9GqCQXhj3GCc2F) | The hub discards the retry when the alarm expires. | `a_failed_last_second_buzz_expires_with_the_alarm` |

The controller stops vibration on both sides at once. If it rejects the stop, the hub retries for up to three minutes. Each retry restores vibration for the other sleeper. See `a_failed_clear_retries_only_while_the_cancelled_side_can_still_vibrate`.

### Alarm heat and naps

| Scenario | Expected result | Regression test |
|---|---|---|
| [Away during a standalone warm-up](https://app.todoist.com/app/task/6j99p8qfXPJF4Rpm) | The hub sends Off on its next tick. A newer manual command takes priority. | `away_stops_only_active_standalone_heat_on_the_next_tick` |
| [Dawn begins during a warm-up](https://app.todoist.com/app/task/6j99p8rrFw5Xg94F) | The alarm keeps its temperature through the tick that starts the alarm. The other side follows its own schedule. | `dawn_respects_alarm_heat_only_on_the_warming_side` |
| [A one-time alarm ends a scheduled night](https://app.todoist.com/app/task/6j99p92VM8M2Hp8F) | With a 30-minute delay, the 8:30 AM alarm keeps its 9:00 AM shutoff across a restart. | `a_one_time_alarm_keeps_its_end_across_restarts_and_only_for_that_night` |
| [A nap ends](https://app.todoist.com/app/task/6j99m6V2MwC378wm) | The hub starts vibration and chimes. Stop and Snooze use the same nap ID across restarts. | `nap_wake_keeps_its_id_and_remaining_side_across_reboots` |
| [Off and On during a nap](https://app.todoist.com/app/task/6j99p9h7Fmc76H2m) | Off ends a shared nap on both sides. Only a partial Off leaves the other side on its original timer. | `off_then_on_during_a_shared_nap_keeps_the_new_session` |

If Dawn and a one-time alarm start together, the alarm keeps its heat even when the hub restarts half a second late. See `dawn_on_a_late_tick_preserves_one_time_alarm_heat_and_shutoff`.

Older hubs saved standalone timers without a profile ID. After an upgrade, Away cannot identify those timers. Manual Off still works.

### Cooling, phase changes and daily prime

| Scenario | Expected result | Regression test |
|---|---|---|
| [Cool fast ends during a nap](https://app.todoist.com/app/task/6j99p9jv5wr8xVhF) | The hub restores the previous target for the remaining nap time, even after a restart. | `cool_fast_restores_the_nap_after_a_restart_during_or_after_cooling` |
| [Away during Cool fast](https://app.todoist.com/app/task/6j99p9QqH829RpMm) | On its next tick, the hub stops cooling on that side. The other side keeps its timer. | `away_cancels_cool_fast_on_the_next_tick_only_on_its_side` |
| [The hub lacks a time zone](https://app.todoist.com/app/task/6j99p9vhWhm2X7hF) | During a one-hour nap, five minutes of cooling gives the controller a 300-second countdown. The nap alarm keeps its original time. | `cool_fast_command_restores_a_nap_after_an_immediate_restart_without_a_time_zone` |
| [Two phases use the same temperature](https://app.todoist.com/app/task/6j99p9FC5C98VQRF) | The next phase restores its scheduled temperature once. A side that the sleeper turned off stays off. | `equal_levels_reset_manual_temperature_once_per_phase_and_respect_off` |
| [Daily prime coincides with a warm-up](https://app.todoist.com/app/task/6j99m7J6225wVwWF) | The hub skips priming for the day even if the controller still reports both sides off. | `protects_standalone_warmup_and_its_timer_with_stale_power` |

If Cool fast interrupts a warm-up at 6:42 AM and ends at 6:47 AM, the hub resumes heat until the original shutoff. See `cooling_ends_during_alarm_heat_without_losing_the_shutoff`.

If cooling spans a phase change, only the cooled side resumes its schedule when cooling ends. See `cooling_across_equal_phases_restores_only_the_cooled_side`.

The hub also skips priming if either side reports [bed occupancy](https://app.todoist.com/app/task/6j8FqM5jXRHP5qFm) within the last minute. See `prime_uses_fresh_readings_on_both_sides` and the [daily prime rules](API.md#daily-prime).

### Profile edits and imported bedtimes

| Scenario | Expected result | Regression test |
|---|---|---|
| [Two phones save the same profile](https://app.todoist.com/app/task/6j99m735fxJxhCfm) | The first save wins. The second phone must reopen the profile. A stale edit cannot restore a disabled alarm. | `stale_saves_cannot_restore_disabled_alarms_or_undo_a_rename` |
| [A profile write fails](https://app.todoist.com/app/task/6j99pC5pGJjFMG7F) | If the hub cannot save an alarm removal, the alarm stays active through a restart. The same edit can succeed on retry. | `failed_alarm_removal_keeps_the_same_revision_live_and_on_disk` |
| [A profile switch fails](https://app.todoist.com/app/task/6j99pC4fcQFjPMgm) | The previous sleeper keeps the side and alarms if either profile changes or the hub rejects the new name. | `a_switch_requires_current_revisions_for_both_sleepers`, `claim_requires_exact_owners_and_commits_both_sides_together` |
| [Upgrade an older profile](https://app.todoist.com/app/task/6j99p968Hh8hjGFm) | A missing list becomes a daily routine with the original time, temperature, Base preset and sound. An empty list stays empty. | `load_upgrades_only_missing_routines_and_keeps_the_night_across_restarts` |
| [Import an enabled free-sleep bedtime](https://app.todoist.com/app/task/6j99m6ppF28jpRhm) | The first night starts at 10 PM. The temperature changes at 11 PM and 5 AM. Disabled nights stay off. | `the_first_imported_night_runs_its_phases_and_skips_disabled_nights` |
| [Edit bedtime on Android or the web](https://app.todoist.com/app/task/6j94HmMM5695vCPF) | A Friday routine at 12:30 AM starts on Saturday morning. The apps and MCP use the first enabled routine for each evening. | `Friday after midnight belongs to Friday evening, even when the clock reads Saturday`, `list_profiles follows the first enabled routine on each evening` |
| [A running profile changes sides](https://app.todoist.com/app/task/6j99m6rqHf95wwRm) | The new side takes over at the current temperature with the time left. The hub stops scheduled heat on the old side. Manual controls and Cool fast stay on their original side. | `a_running_night_moves_across_schedule_and_runtime_writes`, `shared_night_transfers_only_the_changed_side` |
| [One sleeper enables Away](https://app.todoist.com/app/task/6j99m77wq52P82Qm) | The partner keeps one continuous night across Away, a restart and the other sleeper’s return. | `partner_keeps_one_night_through_away_and_return` |

When a one-time alarm fires, the hub rejects an older draft that still shows the alarm as enabled. See `a_consumed_alarm_invalidates_an_open_profile_editor`.

A failed save, switch or deletion also keeps the current nap and snooze. See `failed_profile_writes_preserve_the_live_night_and_disk`.

The [import preview](migrating-from-free-sleep.md#what-carries-over) lists differences between nights. A Sunday start at 12:30 AM belongs to Saturday evening. See `after_midnight_power_on_uses_the_previous_evening`.

### Phone alerts and Stop

| Scenario | Expected result | Regression test |
|---|---|---|
| [A ringing alarm loses its profile](https://app.todoist.com/app/task/6j99p82RcrPxvC8m) | The app shows Stop even with no profiles. Stop targets the live alarm by ID. A partner keeps their own alarm. | `deletingTheLastProfileKeepsStopForTheLiveAlarm` |
| [Off on the hub](https://app.todoist.com/app/task/6j99WVVrvCCX2WGm) | A connected phone skips the wake only if every side of that profile skips it. A new alarm at the same time still works. | `phone_alerts_skip_only_the_cancelled_occurrence_on_all_profile_sides`, `offSkipsOneWakeAndKeepsOtherDaysAndNewAlarms` |
| [iOS launches with no alarms](https://app.todoist.com/app/task/6j99pC8XC22RMJxm) | At the first sync, iOS removes obsolete Bedussi alerts even when the current schedule is empty. | `coldLaunchRemovesOnlyObsoleteBedussiRequests` |
| [The last profile disappears](https://app.todoist.com/app/task/6j99pCPRwH67mPqF) | The phone removes pending alerts when the hub sends an empty profile list. They stay gone after relaunch. | `removingTheLastProfileClearsPendingRequestsAcrossRelaunch` |
| [The hub runs in shadow mode](https://app.todoist.com/app/task/6j99pCh5hCwRpqqF) | Phones clear Bedussi alerts in shadow mode. When control returns, the phones schedule current alarms and snoozes. | `shadowModeClearsRepeatsAndSnoozesUntilControlReturns` |
| [All alarm outputs are off](https://app.todoist.com/app/task/6j99m7PM46xhx8cm) | The apps warn when the bed cannot vibrate, play sound or warm up. A muted speaker counts as silent. The sleeper can still save a phone-only alarm. | `bedOutputs`, `phoneOnly`, `an explicit volume overrides the speaker volume, including zero` |
| [The phone travels to another time zone](https://app.todoist.com/app/task/6j99pCQ6rXFFXx9F) | The phone uses the time zone of the bed for one-time alarms and repeats. Snoozes keep their original deadline. | `phoneAlarmsFollowTheBedAcrossZoneChanges`, `phoneAlarmsUseTheFirstFoldAndPreserveMinutesAcrossTheGap`, `bed time determines both one-time and repeating alerts across DST and travel` |

For example, you turn both sides off before a Tuesday alarm. The phone skips this Tuesday and keeps next Tuesday. Other weekdays keep their alerts.

When clocks jump from 2 AM to 3 AM, a 2:30 AM alarm rings at 3:30 AM. When 1:30 AM occurs twice, the hub uses the first occurrence.

For [repeats between syncs](https://app.todoist.com/app/task/6j9GqCXg4PQRFrpm), Android schedules each weekday in the time zone of the bed. It renews the alert after delivery or a reboot. See `sixteen daily alarms retain the same weekly rules beyond the old horizon`.

iOS uses daily or weekly repeats when possible. After a skip or a clock change, it can reserve individual dates until the next sync. The app schedules the earliest alerts first within its 64 available slots. If those dates run out, open the app to restore repeats. See `skippedWeekKeepsLaterWeeksAcrossDSTAndReleasesSlotsOnRestore`.

The hub cannot wake a disconnected phone to cancel a local alert. The phone needs the [skipped alarm data](API.md#schedules) before the alarm time.

The [iOS tests](../ios/BedussiKit/Tests/BedussiKitTests/PhoneAlarmTests.swift) and [Android tests](../expo/src/components/alarms/notifications.test.mts) cover changes during a save. An older request cannot restore an alert after cleanup. The [iOS controls](../ios/BedussiKit/Tests/BedussiKitTests/NetworkHubTests.swift) and [shared client tests](../hub-client/test/alarms.test.ts) cover simultaneous rings.

### Desktop access while the Pod is offline

If you unplug the Pod, the [desktop app](https://app.todoist.com/app/task/6j9jHhrfc2VHcxxm) still opens. Bed controls need the Pod.
Docker probes `/auth/session` so Traefik keeps the app available. The recorder reports HTTP 503 on `/health` when the streams go stale.

The [logger test](../logger/test_webserver.py) `test_desktop_stays_available_when_pod_is_offline` runs the Docker probe and tests the login requirement.

## Open cases

Automated tests cover every case from the December 13 review. The [tests on the bed](#tests-on-the-bed) still need device results.

## Tests on the bed

The [alarm test](https://app.todoist.com/app/task/6j8HfrJv2m9vP3Cm), [Android notification test](https://app.todoist.com/app/task/6j8qc6vXJmh9cjJm) and [overnight restart test](https://app.todoist.com/app/task/6j8mjpj75rmqMpVm) await device results. For the [Saturday alarm test](https://app.todoist.com/app/task/6j9CRMf9X2xP4fHm), record the controller countdown at warm-up, after Stop and at shutoff.

For the phone tests, use a test profile on a connected phone. Turn the bed off before an alarm and wait for the app to sync. Put the app in the background. Make sure that the skipped wake stays quiet and the next eligible wake rings.

Set the phone to a different time zone from the bed. Schedule a one-time alarm and a weekly alarm. Make sure that each phone alert matches the time when the bed rings. Repeat with all bed outputs off. Make sure that the app warns you before you save. Test the phone alert with notifications enabled.

Repeat with shadow mode active. Return to control mode and make sure that alerts resume. Close the app and disable the last alarm from another phone. Reopen the app and make sure that the old alert stays quiet. Repeat after removal of the last test profile.

For the [nap test](https://app.todoist.com/app/task/6j9CXrpmRQ3WcgRm), start a nap on both sides. Turn one side off and back on. Make sure that both sides turn back on. At the end, make sure that neither side vibrates. Start another nap. Try Snooze and Stop from each app.

During a longer nap, run Cool fast for five minutes. Make sure that the controller shows five minutes. After cooling, make sure that the nap resumes at its previous target and ends on time.

For the [prime test](https://app.todoist.com/app/task/6j8FqMXqRJvR7JwF), record the skip reason during a warm-up and again with an occupied side.

## Updating this guide

1. Add a scenario with the starting conditions, visible result and task link.
2. After a fix, move the case to the tested section and name the passing test.
3. For a device test, record the build, date and observed result.
4. For public docs, use the confirmed examples and omit internal links and test names.

Run `cargo test --locked -p bedussi-hub` from the repository root. The tests live in the [scheduler](../crates/bedussi-hub/src/schedule.rs), [recovery code](../crates/bedussi-hub/src/schedule/runtime.rs), [API](../crates/bedussi-hub/src/api.rs), [routines](../crates/bedussi-hub/src/schedule/routines.rs) and [importer](../crates/bedussi-hub/src/free_sleep.rs).

Run `swift test --package-path ios/BedussiKit` from the repository root for the iOS cases. Run `node --test 'expo/src/**/*.test.mts'` for Android and web. Run `npm --prefix hub-client test` for the shared client. Run `npm --prefix mcp test` for MCP.
