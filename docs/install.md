# Install Bedussi

Rooting the hub, installing Bedussi and pairing your phone. The easiest way is to let an AI coding agent do it with you.

## With an AI coding agent (recommended)

Open an AI coding agent that can run commands on your Mac (Claude Code, Codex or similar) in an empty folder and paste this. It runs every command and tells you what to do with your hands, one step at a time.

```text
Install Bedussi on my Eight Sleep Pod hub. Clone
https://github.com/jasoncronje/bedussi if it isn't here yet, then follow
docs/agent-runbook.md exactly. I do the physical steps; you run everything
else and tell me what to do one step at a time.
```

> [!CAUTION]
> The agent can't see the board. Measure **3.3 V** on the serial adapter yourself and never wire its VCC pin: either mistake can kill the hub for good.

You still need the parts in [Root the hub, What you need](runbooks/root-pod4.md#what-you-need), and Xcode with an Apple ID for the iPhone app. The agent follows the [agent runbook](agent-runbook.md). The same prompt covers [rooting the hub](runbooks/root-pod4.md), the hardest part.

## By hand

Copy a signed release of the hub program from your Mac to your rooted hub. The hub itself needs no internet. It starts in **shadow mode**: Eight Sleep's software keeps running the bed while Bedussi watches and serves its state. You switch to control mode when you're ready.

> [!NOTE]
> You need a rooted hub with SSH on port 8822 first. See [Root the hub](runbooks/root-pod4.md).

> [!TIP]
> **Coming from free-sleep?** Use [Moving from free-sleep](migrating-from-free-sleep.md) instead: one script, and it can go back. While free-sleep is running or enabled, `install.sh`, `takeover.sh` and `restore.sh` stop without changing anything, so the two never both run the bed.

### What you need

- The Bedussi repo on your Mac: `git clone https://github.com/jasoncronje/bedussi`
- Rust (`rustup`). The installer builds a small tool that checks each release's signature on your Mac.
- Only to build the hub program yourself (`--dev`): the hub's target and tools, and [Zig](https://ziglang.org) on your `PATH` (`brew install zig`) as the C compiler.

  ```sh
  rustup target add aarch64-unknown-linux-musl
  rustup component add llvm-tools
  ```

- The SSH key from the root guide at `~/.ssh/bedussi_pod`.
- The hub's address on your network, for example `192.168.1.50`.

### 1. Tell the scripts where the hub is

```sh
echo 192.168.1.50 > tools/hub/.hub-address
```

The file is git-ignored. You can also set `HUB=...` in front of any script instead.

### 2. Install

```sh
tools/hub/install.sh latest
```

This downloads the newest stable release from GitHub, checks its signature and checksum on your Mac, copies it over SSH and starts it as a service. Everything goes on the hub's card, so it survives a reboot. If no phone is paired yet, it shows the pairing QR code.

**You should see** `Signature and checksum good`, then `Installed <version>.`

- A specific version: `tools/hub/install.sh 0.2.0`. The newest nightly: `tools/hub/install.sh nightly`.
- Build from this checkout instead (unsigned, for development): `tools/hub/install.sh --dev`. Until the first release is published, this is the only way.

Run it again later to update, or update from the app. It keeps the mode, the hub's certificate and your paired phones, and the hub keeps the previous version to go back to. See [Releases and updates](RELEASES.md).

### 3. Pair your phone

Follow [Pair the app](pair.md). In shadow mode the app shows the bed's live state, but the controls are off.

### 4. Hand the bed to Bedussi

```sh
tools/hub/takeover.sh
```

This stops Eight Sleep's controller and lets Bedussi run the bed. The bed keeps its current temperature during the switch.

**You should see** `Bedussi is in control: frank connected after Ns`.

> [!IMPORTANT]
> In control mode the Eight Sleep app can no longer change the temperature. Bedussi runs your profiles and schedules from the hub.

## Undo

| To | Run |
|---|---|
| Give control back to Eight Sleep's software | `tools/hub/restore.sh` |
| Remove Bedussi from the hub | `tools/hub/remove.sh` (add `PURGE=1` to also delete paired phones and the certificate) |
| Put the whole hub back to factory | [Root the hub, step 15](runbooks/root-pod4.md#15-go-back-to-stock) |

After an Eight Sleep firmware update the hub comes back stock. Bedussi's folder stays on the card, so root again and rerun `tools/hub/install.sh latest`.
