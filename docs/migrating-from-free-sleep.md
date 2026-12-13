# Moving from free-sleep

For a Pod 4 hub that already runs [free-sleep](https://github.com/throwaway31265/free-sleep). It has root and SSH already, so there is nothing to open or solder. One script moves the bed to Bedussi, and the same script moves it back.

## With an AI coding agent (recommended)

Open an AI coding agent that can run commands on your Mac (Claude Code, Codex or similar) in an empty folder and paste this. It runs every command and checks each step with you.

```text
Move my Eight Sleep Pod hub from free-sleep to Bedussi. Clone
https://github.com/jasoncronje/bedussi if it isn't here yet, then follow
the "Moving from free-sleep" part of docs/agent-runbook.md exactly. Ask me
before anything that changes the hub.
```

The agent follows the [agent runbook](agent-runbook.md). The rest of this page is the same thing by hand.

## By hand

### What you need

- SSH to the hub on port 8822 with a key: free-sleep's `setup_ssh.sh` (its install step 18) sets this up. Bedussi's scripts use `~/.ssh/bedussi_pod`; to use your own key, put `KEY=~/.ssh/<your key>` in front of each command.
- The rest of [Install, What you need](install.md#what-you-need): the Bedussi repo and Rust on your Mac.
- The hub's address in `tools/hub/.hub-address` ([Install, step 1](install.md#1-tell-the-scripts-where-the-hub-is)).

### Move to Bedussi

```sh
tools/hub/migrate.sh latest
```

(`tools/hub/migrate.sh --dev` builds from this checkout instead, as with `install.sh`.)

The script:

1. **Checks the hub, changing nothing:** free-sleep is installed, it's a Pod 4 (frank's socket is `/persistent/deviceinfo/dac.sock`) and frank is running.
2. **Backs up** free-sleep's settings and schedules to your Mac (`~/Library/Caches/bedussi/free-sleep-backup/`), and writes what it's about to change to the hub, next to free-sleep's data.
3. **Installs Bedussi in shadow mode.** free-sleep keeps running the bed meanwhile.
4. **Shows your free-sleep schedules as Bedussi profiles** and asks whether to import them (see [What carries over](#what-carries-over)). Then counts your free-sleep [health history](#health-history) and asks whether to import that too.
5. **Switches:** stops and disables free-sleep, writes what you chose to import, and starts Bedussi in control mode. The bed keeps its state for the few seconds in between. If frank hasn't connected to Bedussi within 90 seconds, the script puts free-sleep back by itself.

**You should see** `Bedussi is in control: frank connected after Ns`, then `Done`.

Then [pair the app](pair.md). Unlike a new install, the script skips shadow mode: Bedussi runs the bed straight away.

### Go back to free-sleep

```sh
tools/hub/migrate.sh --undo
```

This stops Bedussi, turns off Eight Sleep's `dac` again as free-sleep had it, and enables and starts free-sleep. free-sleep's files, data, firewall and SSH setup were never touched, so it comes back as it was. Bedussi's files stay on the hub. To remove them too, run `tools/hub/remove.sh` afterwards: it says free-sleep is running and skips handing the bed to Eight Sleep, which is what you want.

**By hand,** if the script can't reach the hub or its record is gone:

```sh
systemctl disable --now bedussi-hub
echo shadow > /persistent/bedussi/mode
systemctl mask dac
systemctl enable --now free-sleep
```

## What carries over

You see the result before anything is saved.

| free-sleep | Bedussi |
|---|---|
| Each side's schedule | One profile per side (paused if that side never ran) |
| Power on | Each enabled day keeps its start time and temperature. Disabled days stay off. |
| Temperature set points | Night (first point) and dawn (last point) |
| Different days | The most common schedule sets the phase delays, later temperatures and shutoff delays for all nights. The preview lists differences. |
| Alarms | Same times and days, warming to the alarm temperature over 20 min |
| Time zone, daily prime | The same |
| Tap gestures | The same gestures per side, on that side's profile. A temperature tap moves in Bedussi's steps (2.75 °F each), so 1 °F becomes one step. Alarm taps stop or snooze the alarm, which free-sleep never did |

Bedussi groups bedtimes by evening. For example, a Sunday start at 12:30 AM belongs to Saturday evening. If two starts map to one evening, the preview lists the start that Bedussi skips.

Temperatures convert exactly. A hub that already has Bedussi profiles keeps them.

**Not imported:** °C/°F, since the app sets the unit on each phone (the preview tells you which to choose). Daily reboot: Bedussi doesn't reboot the hub. free-sleep's movement table.

### Health history

If free-sleep's biometrics were on, it kept sleep records and heart rate, breathing and HRV readings in `/persistent/free-sleep-data/free-sleep.db`. The preview counts them:

```text
free-sleep's health history:
  Sleep records: 212 (110 left, 102 right), 2026-05-02 to 2026-12-09
  Vitals readings: 48930 (48930 heart rate, 40112 breathing, 39870 HRV), 2026-05-01 to 2026-12-09
Import this history into Bedussi? [y/N]
```

| free-sleep | Bedussi |
|---|---|
| Sleep record (in, out, present and absent intervals, exits) | A session on that side, marked `free-sleep`: in-bed stretches, exits, night (3 h or more in bed) or nap, the wake date in the hub's time zone |
| Heart rate, breathing, HRV readings | Kept as they are, apart from the hub's own readings, and summarised for each session |

- free-sleep's own figures, not recomputed: they come from its algorithms and aren't comparable with Bedussi's. A free-sleep HRV or breathing of 0 means it had none, and is left out.
- Imported once: running the import again adds nothing twice. A free-sleep night that overlaps a night Bedussi recorded itself (in shadow mode, during the move) is skipped; Bedussi's own wins.
- free-sleep's database is copied and the copy is read, after free-sleep has stopped. The original is never changed, so `--undo` gives free-sleep back all its history, and moving again later doesn't duplicate anything.
- Kept forever, unlike the hub's own 10-second readings (30 days).

`HISTORY=yes` or `HISTORY=no` answers the question without asking. To import it later, with Bedussi stopped for a moment:

```sh
ssh -i ~/.ssh/bedussi_pod -p 8822 root@<hub> 'systemctl stop bedussi-hub &&
  /persistent/bedussi/bin/bedussi-hub import-free-sleep-history --write /persistent/free-sleep-data/free-sleep.db;
  systemctl start bedussi-hub'
```

## If something goes wrong

The script never leaves both programs running the bed. Where it stopped tells you who is in charge:

| Where it stopped | Who runs the bed | What to do |
|---|---|---|
| **Can't reach the hub** | free-sleep | Check the hub's address and your SSH key ([What you need](#what-you-need)) |
| **The check** ("No free-sleep", "not the Pod 4 socket", "frank is not running") | free-sleep. Nothing was changed. | Fix what it names, then run it again |
| **"Already moved to Bedussi"** | Bedussi | Nothing. To go back: `migrate.sh --undo` |
| **Install** | free-sleep | Fix the error, then run it again. It keeps the record from the first run. |
| **The import preview** | free-sleep, then Bedussi | It goes on without importing. Set up profiles in the app. |
| **"The health history import failed"** | Bedussi | Nothing was imported and free-sleep's data is untouched. [Import it later](#health-history). |
| **The switch** ("frank did not connect", "free-sleep did not stop") | free-sleep. The script went back by itself. | [Open an issue](https://github.com/jasoncronje/bedussi/issues) with the output and `journalctl -u bedussi-hub -n 100` |
| **`--undo`** ("free-sleep did not start") | Nobody: the bed holds its last temperature | Run the [by-hand steps](#go-back-to-free-sleep), then `journalctl -u free-sleep -n 100` |

**Something off later, on Bedussi?** `tools/hub/migrate.sh --undo` puts free-sleep back as it was.
