# Capture toolkit (Phase 1, Stages 1–3)

Shell scripts that root-you-already-did aside, **watch** the stock Eight Sleep
software and record what it does, so later phases can rebuild it. They run from
the Mac and reach the hub over SSH (port 8822, set up in
[`docs/runbooks/root-pod4.md`](../../docs/runbooks/root-pod4.md)).

**None of this has been tested against a real Pod 4** — there's no device yet.
The scripts are written to fail loudly and change as little as possible, but
treat the first run on the hardware as the real test. Where a command depends on
a tool the hub may not have, the script checks and tells you.

## Ground rules these scripts follow

- **Read-mostly.** Stage 1 changes nothing. Stage 2 writes only recording files
  under one working dir on the hub and (for `frank`) attaches `strace`. **No
  Eight Sleep service is ever stopped** — the bed must keep working so there's
  something to record.
- **Recordings are private** (biometric + home-network data). They land under
  `captures/`, which is git-ignored. **Never commit a recording.**
- **No secrets in the repo.** The hub address, key and password come from you at
  run time (argument or environment), never from a file here.
- **Everything undoable.** The only lasting thing on the hub is the working dir
  `/persistent/bedussi-captures/`, and Stage 3 (`pull.sh`) deletes the files it
  copies. Remove the dir yourself when done: `ssh … 'rmdir /persistent/bedussi-captures'`.

## Setup

Every script takes the hub address as its first argument, or `$BEDUSSI_HUB`:

```sh
export BEDUSSI_HUB=192.168.1.50      # your hub's IP
export BEDUSSI_KEY=~/.ssh/bedussi_pod   # the private key from the runbook
# optional: BEDUSSI_PORT (default 8822), BEDUSSI_USER (default root),
#           BEDUSSI_HUB_WORKDIR (default /persistent/bedussi-captures)
```

Then, e.g. `tools/capture/inventory.sh` (address from the env) or
`tools/capture/inventory.sh 192.168.1.50`.

## Order to run them

| # | Script | What it does | Changes on the hub |
|---|---|---|---|
| 1 | `inventory.sh` | Stage 1. Collects hardware, OS, processes, services, sockets, radios, Eight Sleep file listings, and which capture tools exist. **Run this first** — the Base/speaker/raw scripts decide their method from it. | **Nothing.** Reads only. |
| 2 | `capture-frank.sh` | Records `dac.sock` traffic between `dac` and `frank` via `strace` on frank. | Trace file in the working dir; `strace` attached to frank while recording (frank keeps running). |
| 3 | `capture-base.sh` | Records the hub↔Base link. Picks btmon/hcidump/tcpdump from Stage 1. | Trace file in the working dir. |
| 4 | `capture-speaker.sh` | Records the hub↔speaker link, plus a read-only snapshot of where sound files live and what plays them. | Trace + listing files in the working dir. |
| 5 | `capture-raw-sensors.sh` | Records raw sensor data for whole nights (`.RAW` files or the NATS `raw` stream). Starts detached; stop in the morning. | Copies `.RAW` (originals kept) or reads NATS, into the working dir. |
| 6 | `capture-cloud.sh` | Records which cloud hosts the hub talks to and when — **hostnames + timing only, no payloads**. | Capture file in the working dir. |
| – | `nightsink.py` | **Legacy:** the data logger container ([logger/](../../logger/README.md)) now records every night on its own; use this only as a fallback. Records every `rawmem.>` NATS message for a whole night, streamed over SSH to the Mac as hourly gzip files in `captures/<date>/night/` (`nightrec.py` runs on the hub). Use instead of `capture-raw-sensors.sh`: the hub has no `gzip` and `/persistent` holds only ~195 MB. Run: `tools/capture/night.sh start <hub> [hours]` (a launchd job, so it outlives the shell that started it); `night.sh status`; `night.sh stop`. | **Nothing.** |
| 7 | `pull.sh` | Stage 3. Copies every recording to `captures/<date>/pulled/`, verifies hashes, then deletes the verified files from the hub. | **Deletes** the recording files it safely copied. |

You don't have to do 2–6 in one sitting. Each is independent. During each
Stage 2 capture you'll be prompted to do actions in the Eight Sleep app one at a
time; the script writes a timestamped `actions.log` so the app actions can be
lined up against the recording afterwards. **Do each action and wait for the bed
to actually respond before pressing Enter.**

## What lands on the Mac

```
captures/<date>/
  inventory/inventory.txt        # Stage 1
  frank/actions.log              # Stage 2 timelines
  base/actions.log
  speaker/actions.log  speaker/audio-layout.txt
  cloud/actions.log
  pulled/…                       # Stage 3: the recordings themselves
```

`captures/` is git-ignored in full.

## Method notes / fallbacks

- **frank (`dac.sock`)** — preferred method is `strace` on frank's read/write
  syscalls (PHASE-1.md's first choice). It does not stop or replace frank; it
  attaches via ptrace, which adds a little latency and detaches on stop. If
  `strace` isn't on the hub, the script stops and tells you to cross-compile a
  static aarch64 `strace` and `scp` it over. The **fallback** — a `socat` relay
  between frank and dac — is documented in a comment at the end of
  `capture-frank.sh`. It requires restarting frank once, which Phase 1 otherwise
  avoids, so it's a last resort.
- **Base / speaker transport is unknown.** Those scripts print the relevant parts
  of the Stage 1 inventory and pick a recorder from what's present:
  `btmon` (btsnoop, preferred) → `hcidump` (text) → `tcpdump` (only if the link
  turns out to be Wi-Fi). If none are on the hub, they stop and say what to
  provide for the transport Stage 1 revealed.
- **Raw sensors** may come as `.RAW` files (which RESEARCH.md says may only
  appear when the hub is offline) or via NATS. The script detects which. The
  *proper* recorder is `crates/bedussi-observe` (see its README): it watches
  both sources, writes binary-safe RAW files into
  `/persistent/bedussi-captures/observe` (so `pull.sh` collects them), and
  keeps to a disk cap. `capture-raw-sensors.sh` still works as a fallback; in
  NATS mode it uses the `nats` CLI, whose text output isn't binary-safe.
  **Stop `bedussi-observe` before running `pull.sh`**, which deletes the
  files it copied, including the one being written.
- **Decoding `frank` traces** on the Mac after `pull.sh`:
  `cargo run -j 2 -p bedussi-observe -- decode-frank captures/<date>/pulled/frank.log`.
- **Cloud** capture never decrypts payloads — it records DNS names and TCP SYNs
  only (or coarse `ss` snapshots if `tcpdump` is absent).

## Tools the hub may be missing

Stage 1's "CAPTURE TOOLS PRESENT?" section tells you which of `btmon`,
`hcidump`, `strace`, `tcpdump`, `nats`, `python3`, `dbus-monitor` exist. The hub
is a small Yocto/BusyBox system and may have few of them. Where one is missing,
cross-compile it for aarch64 (static), `scp` it into the working dir, and put it
on `PATH` for the session. The cross-compile setup isn't decided yet (see
PHASE-1.md).
