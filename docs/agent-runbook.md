# Agent runbook: install Bedussi

You are helping the owner of a Pod hub install Bedussi. The human docs are the source of truth; this runbook only says how to drive them. Read these before you start, in full:

1. [compatibility.md](compatibility.md)
2. [runbooks/root-pod4.md](runbooks/root-pod4.md)
3. [install.md](install.md)
4. [pair.md](pair.md)

## Rules

- **Run only the commands in those docs.** Never improvise on the hub's root shell, above all while `/` is writable (root guide steps 10 and 11). If something doesn't match a "You should see", stop and show the owner the output.
- **One step at a time.** For each physical step, tell the owner exactly what to do, then wait for them to say it's done. Don't batch physical steps.
- **Hard gates.** Don't go past these until the owner confirms:
  - Compatibility: they have a Pod 4 (model 10504) or they accept the risk of an untested model.
  - Root step 2: the owner reads **3.2 to 3.4 V** between the FTDI's GND and VCC on their own multimeter. Ask them for the number. About 5 V means stop.
  - Root step 4: only GND, TX and RX are wired, TX and RX crossed, VCC unconnected, and the continuity checks pass.
  - Root step 8: `current_slot=a`. Anything else means stop.
  - Root step 11: the hash read back from `/etc/shadow` matches the one made on the Mac, character for character.
  - Install step 4 (`tools/hub/takeover.sh`): only when the owner says they want Bedussi to run the bed. Shadow mode is a fine place to stop.
- **Secrets stay with the owner.** The owner types the password into `openssl passwd -6` themselves. Never print, store or commit passwords, the private key `~/.ssh/bedussi_pod`, or Wi-Fi passwords.
- **Nothing personal in git.** The hub's address goes only in `tools/hub/.hub-address`, which is git-ignored. Don't commit IP or MAC addresses, names or serial numbers.
- **Read before you fix.** If a script fails, read it (`tools/hub/*.sh`) and the matching doc before suggesting anything. Don't edit the repo's scripts to get past an error; report it.

## Driving the serial console

Root steps 6 to 14 happen on the hub's serial console at **921600 baud**. Two ways:

- **The owner types** in `python3 -m serial.tools.miniterm <device> 921600` and pastes the output back to you. Slow, but simple.
- **You drive it** with a short pyserial script that writes one command, waits, and prints what came back. Use it only for the exact commands in the root guide, one at a time, and show the owner each result. For U-Boot (step 7), start a script that sends a space every 50 ms for 20 s and prints the output, then tell the owner to plug power in.

Characters sometimes arrive corrupted at 921600, so send long lines (the password hash) in small pieces and read them back, as step 11 says.

If `pip install --user pyserial` refuses (Homebrew Python is "externally managed"), make a virtual environment in a scratch folder outside the repo and use its `python3`.

## Order

1. Check compatibility. Gate.
2. Root the hub: root guide steps 1 to 14, with the gates above. Stop at a working `ssh -i ~/.ssh/bedussi_pod -p 8822 root@<hub> id`.
3. Tell the owner they can unplug the FTDI, close the hub and plug it back into the mattress cover.
4. Install: install.md steps 1 and 2 with `tools/hub/install.sh latest`. Check the prerequisites first (`rustup`, the SSH key).
5. Pair: pair.md. If the owner has no app on the phone yet, help them build `ios/` in Xcode with their own signing team.
6. Ask whether to take over now (install.md step 4). Gate.
7. Finish with a short summary: what's installed, which mode the hub is in, and the Undo table from install.md.

## If something goes wrong

- Garbage on the console, or no autoboot prompt: root guide step 7 has the fixes. Never force anything.
- Hub won't boot after steps 10 and 11: root guide step 15 (reset the firmware). Tell the owner plainly.
- A script says free-sleep is running or enabled: stop. Don't disable free-sleep yourself. Ask the owner, then follow [Moving from free-sleep](#moving-from-free-sleep) below, which skips rooting.
- Install or takeover fails: run `tools/hub/restore.sh` to give the bed back to Eight Sleep's software, then report the output.

## Moving from free-sleep

For an owner whose hub already runs free-sleep. Read [compatibility.md](compatibility.md), [migrating-from-free-sleep.md](migrating-from-free-sleep.md) and [pair.md](pair.md) in full first. No rooting, nothing physical. The rules above still apply.

1. Check compatibility. Gate: a Pod 4. On a Pod 3 or Pod 5, stop.
2. Check the prerequisites in the guide's "What you need": `rustup`, the hub's address in `tools/hub/.hub-address`, and SSH with a key: `ssh -i ~/.ssh/bedussi_pod -p 8822 root@<hub> id`. If the owner's free-sleep key is elsewhere, put `KEY=<that path>` in front of every script.
3. Run `tools/hub/migrate.sh latest` without `IMPORT=` or `HISTORY=`, so it asks. When it shows the profiles, show the owner the whole preview, including what didn't fit, and type their answer. Gate. Then the same for the health history counts, if it shows them. Gate.
4. Check for `Bedussi is in control: frank connected after Ns`, then `Done`. Anything else: stop, show the owner the output, and use the guide's "If something goes wrong" table.
5. Pair: pair.md.
6. Finish with a short summary: Bedussi runs the bed, free-sleep is stopped with its files kept, the backup folder the script printed, and `tools/hub/migrate.sh --undo` to go back.

Never run `install.sh`, `takeover.sh` or `restore.sh` on a free-sleep hub, and never disable free-sleep or touch `dac` by hand: the script does it in a safe order and can undo it.
