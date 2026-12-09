# Install with an AI coding agent

Bedussi was built and installed hands-free with an AI coding agent (Claude Code). You can do the same: the agent runs every command, reads the output and tells you exactly what to do with your hands. You still do the physical work: opening the hub, soldering three wires, plugging power in and scanning a QR code.

> [!CAUTION]
> The agent can't see the board. Two mistakes can kill the hub for good: **5 V on the serial adapter** and **wiring the adapter's VCC pin**. Measure 3.3 V yourself before anything touches the hub, whatever the agent says.

## What you need

- Everything in [Root the hub, What you need](runbooks/root-pod4.md#what-you-need): FTDI adapter, wires, soldering iron or Tag-Connect cable, multimeter, T20 bit.
- A Mac with an AI coding agent that can run shell commands, such as [Claude Code](https://claude.com/claude-code), Codex or Cursor's agent.
- For the iPhone app: Xcode and an Apple ID to sign it. There is no App Store build yet.

## Start

1. Open your agent in an empty folder on your Mac (for example, run `claude` in Terminal).
2. Paste this prompt:

   ```text
   Install Bedussi on my Eight Sleep Pod hub. Clone
   https://github.com/jasoncronje/bedussi if it isn't here yet, then follow
   docs/agent-install.md exactly, section "For the agent". I do the physical
   steps; you run everything else and tell me what to do one step at a time.
   ```

The agent works through the [root guide](runbooks/root-pod4.md), [install](install.md) and [pairing](pair.md) for you, stopping each time it needs your hands or your OK. Plan for about two hours the first time, most of it the hardware.

---

## For the agent

You are helping the owner of a Pod hub install Bedussi. The human docs are the source of truth; this section only says how to drive them. Read these before you start, in full:

1. [compatibility.md](compatibility.md)
2. [runbooks/root-pod4.md](runbooks/root-pod4.md)
3. [install.md](install.md)
4. [pair.md](pair.md)

### Rules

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

### Driving the serial console

Root steps 6 to 14 happen on the hub's serial console at **921600 baud**. Two ways:

- **The owner types** in `python3 -m serial.tools.miniterm <device> 921600` and pastes the output back to you. Slow, but simple.
- **You drive it** with a short pyserial script that writes one command, waits, and prints what came back. Use it only for the exact commands in the root guide, one at a time, and show the owner each result. For U-Boot (step 7), start a script that sends a space every 50 ms for 20 s and prints the output, then tell the owner to plug power in.

Characters sometimes arrive corrupted at 921600, so send long lines (the password hash) in small pieces and read them back, as step 11 says.

If `pip install --user pyserial` refuses (Homebrew Python is "externally managed"), make a virtual environment in a scratch folder outside the repo and use its `python3`.

### Order

1. Check compatibility. Gate.
2. Root the hub: root guide steps 1 to 14, with the gates above. Stop at a working `ssh -i ~/.ssh/bedussi_pod -p 8822 root@<hub> id`.
3. Tell the owner they can unplug the FTDI, close the hub and plug it back into the mattress cover.
4. Install: install.md steps 1 and 2 with `tools/hub/install.sh latest`. Check the prerequisites first (`rustup`, the SSH key).
5. Pair: pair.md. If the owner has no app on the phone yet, help them build `ios/` in Xcode with their own signing team.
6. Ask whether to take over now (install.md step 4). Gate.
7. Finish with a short summary: what's installed, which mode the hub is in, and the Undo table from install.md.

### If something goes wrong

- Garbage on the console, or no autoboot prompt: root guide step 7 has the fixes. Never force anything.
- Hub won't boot after steps 10 and 11: root guide step 15 (reset the firmware). Tell the owner plainly.
- Install or takeover fails: run `tools/hub/restore.sh` to give the bed back to Eight Sleep's software, then report the output.
