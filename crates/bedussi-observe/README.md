# bedussi-observe

The phase 1 recorder. It runs on the hub while Eight Sleep's own software still runs the bed, and only watches:

- It never sends a command to the bed. It has no code that opens `dac.sock`.
- It never stops, restarts or replaces an Eight Sleep program, and never changes the NATS stream.
- Its only network use is one read-only subscription to the NATS server on `127.0.0.1`. Other addresses are refused. No telemetry.

**None of this has run on a Pod 4 hub.** The hub isn't rooted yet. What was checked, and what can only be checked on the device, is listed under [Verified so far](#verified-so-far).

It has three commands:

| Command | Runs on | Does |
|---|---|---|
| `record` | the hub | Copies raw sensor data, unchanged, into rotating RAW files, within a disk cap and a free-space floor. |
| `decode-frank <log>` | the Mac | Prints the `dac.sock` requests and replies from a `capture-frank.sh` strace log, in order. |
| `summary <dir>` | the Mac (or hub) | Per record type: count, time range, gaps, bytes per hour, and what an 8-hour night takes. |

`bedussi-observe help` lists every option.

## `record`

### Sources

Which source a Pod 4 uses with internet on is open question 6 in [PHASE-1.md](../../docs/PHASE-1.md), so `--source auto` (the default) watches both, each whenever it is present:

- **RAW files** in `--raw-dir` (`/persistent`, not recursive, `SEQNO.RAW` skipped). Every poll (2 s), each file that grew is read from the saved offset with `raw_sensor::RawReader::resume`, and the bytes of the new *complete* wrappers are copied unchanged. A wrapper the hub is still writing waits for the next poll. A file replaced under the same name (new inode, or shorter than the offset) is copied again from the start. Files already there at the first start are copied too, unless `--skip-existing`. A big backlog is copied at most 4 MiB per poll (`--copy-budget`), so it never floods the disk.
- **NATS** at `127.0.0.1:4222`, subject `raw.>`. Each message body is the record itself (RESEARCH.md section 6), so it is written inside a RAW wrapper `{seq, data}`: `data` is the message body byte for byte, `seq` counts messages across restarts. If nothing listens on the port, it retries quietly (2 s, doubling to 60 s).

Each source writes its own files, `files-<UTC time>-<nnnn>.RAW` and `nats-<UTC time>-<nnnn>.RAW`, so the output also answers which source this firmware uses. If both turn out to carry the same data, run with `--source nats` or `--source files`.

### How NATS is read, and why

The stream must not change in any way Eight Sleep's software could notice. The ways to read a JetStream stream, from most to least intrusive:

1. **Durable consumer**: stored in the stream and outlives us. Ruled out.
2. **Ephemeral or ordered consumer** (what `nats sub --stream` and free-sleep's `js.subscribe` create): still a consumer on the stream while it exists. With `interest` retention, consumers decide when messages are deleted. With `workqueue` retention, a second consumer can be refused, or take messages away from Eight Sleep's reader. Ruled out.
3. **Direct get / `STREAM.MSG.GET`**: reads stored messages by sequence without a consumer, but means one JetStream API request per message.
4. **Plain core NATS subscription** to `raw.>`: no consumer and no JetStream API call at all. The server hands us a copy of each message as it is published, as it would to any listener. Only one more client connection is visible.

`record` uses option 4. Checked against a real `nats-server` 2.10 with JetStream: with a `raw` stream on `limits` retention, the stream kept all 5 test messages and `consumer_count` stayed 0 while we recorded them; with `interest` retention, it kept 0 messages (nobody else was interested) and we still recorded all 5. Our subscription doesn't count as interest, so it can't change what the stream keeps.

The cost: messages published while `record` isn't running are not recorded. They stay in the stream under its own retention, and backfilling them with option 3 could be added later. The client never publishes; the only things it sends are `CONNECT`, `SUB`, `PING`, `PONG` and `UNSUB`. A server that asks for credentials or TLS is reported in the log and not retried for 10 minutes. free-sleep connects with neither, so neither is expected.

### Output and limits

- **Rotation.** A new file at 32 MiB (`--rotate-size`) or after 60 minutes (`--rotate-mins`). A restart always starts a new file.
- **Every file stays readable.** Only whole wrappers are written, one `write_all` per block. On SIGTERM or SIGINT it finishes the current block, fsyncs, saves progress and exits. After a crash or power cut, a file can end in part of one wrapper; `RawReader` treats that as the end of the file.
- **Progress** (offset and inode per source file, next NATS `seq`) is saved in `--state-dir` (`/persistent/bedussi-observe`), every 30 s (`--sync-secs`) and at stop, always after the data it covers has been fsynced. A crash can repeat up to 30 s of data, but never skips any.
- **Disk cap.** Every 5 s, if our files in `--out` total more than `--max-total` (1024 MiB), the oldest closed ones are deleted until they fit. Only files named `files-*.RAW` or `nats-*.RAW` in `--out` are ever deleted, never the file being written. The total can exceed the cap by at most the open files plus one poll's copy (about 2 × 32 MiB + 4 MiB with the defaults). `--max-total` must be at least twice `--rotate-size`.
- **Free-space floor.** Every 5 s, if free space on the output filesystem (`f_bavail`, which excludes the root reserve) is below `--min-free` (1024 MiB), recording pauses: RAW files stop being read (their data is picked up later if the hub still has it) and NATS messages are dropped and counted. It resumes above `--resume-free` (floor + 128 MiB). If free space can't be read, it pauses.
- **Deleted output.** If the file being written is deleted from under it (for example by `pull.sh`), it notices at the next sync and starts a new file. Anything written in between is lost, so stop the service before pulling (see below).
- **Status.** One log line an hour: bytes per source, NATS messages, drops, paused or not. Errors are logged once per 10 minutes, not on every retry.

### Resource use

Measured in an aarch64 Linux container (Docker on an Apple Silicon Mac, not the hub), with a 1-hour Pod 4 fixture (14.5 MiB): peak RSS 1.7 MB, 0.18 s of CPU to copy the whole hour as a backlog, about 0.2 % of one core while polling idle. The release binary is 662 KB. The systemd unit adds `Nice=15`, idle I/O priority, `CPUQuota=25%` and `MemoryMax=64M`.

The defaults are guesses until the hub's free space and the real data rate are known: check `df -h /persistent`, then set `--max-total` and `--min-free` in the unit. Per the Pod 4 fixture, a night is about 116 MiB; the real figure comes from `summary` after the first night.

## `decode-frank`

```sh
cargo run -j 2 -p bedussi-observe -- decode-frank captures/<date>/pulled/frank.log
```

Reads the strace log that `tools/capture/capture-frank.sh` writes on the hub (`strace -f -tt -xx -s 65535 -e trace=read,write,recv,recvfrom,recvmsg,send,sendto,sendmsg` on `frank`). It handles `[pid N]` prefixes, `<unfinished ...>` / `<... resumed>` pairs, `sendmsg`/`recvmsg` iovecs, short writes, errors, signals and `-y`/`-yy` descriptor annotations.

From `frank`'s side a read is a request from the hub software and a write is a reply. The log also holds `frank`'s serial-port traffic, and the script doesn't pass `-y`, so the `dac.sock` descriptor is found by decoding each descriptor's reads with `frank_proto::capture::decode_requests` and taking the one with the most valid requests. A `-y` annotation naming `dac.sock` wins if present; `--fd N` overrides both. The descriptors and their call counts go to stderr.

Requests and replies are printed in the order they completed, with strace's timestamps. Commands are shown with `frank-proto`'s names and typed arguments; a reply to `DEVICE_STATUS` gets a one-line summary and its raw lines; other replies are printed as escaped text, since their format is unknown. A frame cut off at either end of the recording is reported, as is a request count that doesn't match the reply count.

Limits: descriptors are keyed by number only, so if `frank` reconnects and gets the same number, both sessions run together, and a frame cut by the disconnect can garble the next one. Data beyond strace's `-s` limit is flagged as cut short.

## `summary`

```sh
cargo run -j 2 -p bedussi-observe -- summary captures/<date>/pulled/observe
```

Reads every `.RAW` file in the directory (or one file), in name order, and prints per record type the count, records without `ts`, first and last time, gaps longer than `--gap` seconds (5), size and MiB per hour; overall, the time range, MiB per hour and the size of an 8-hour night. Up to 20 gaps per type are listed (`--all-gaps` for all). Files that end mid-wrapper or contain bytes that can't be RAW data are listed as problems.

## Build for the hub

```sh
rustup target add aarch64-unknown-linux-musl   # once
crates/bedussi-observe/scripts/build-hub.sh
```

The output is `target/aarch64-unknown-linux-musl/release/bedussi-observe`: a static, stripped aarch64 ELF that needs nothing on the hub.

**Build tool: rustup's musl target, linked with `rust-lld`.** This crate and all its dependencies are pure Rust, so nothing needs a C cross-compiler. The `aarch64-unknown-linux-musl` standard library ships musl's C runtime, and `rust-lld` comes with every Rust toolchain. That is one download and no new tools. The alternatives each add something big for no gain here: `cross` needs Docker and a large image per target; `cargo-zigbuild` needs Zig; a GNU or musl cross-GCC needs Homebrew taps and a toolchain build. If a C dependency is ever added, `cargo-zigbuild` is the next step.

The hub is assumed to be an NXP i.MX8M Mini (Cortex-A53, ARMv8.0-A, 64-bit). That is confirmed only on a Pod 3. The binary targets baseline ARMv8-A, which any 64-bit ARM core runs. Check `uname -m` says `aarch64` before installing.

## Install on the hub

Needs root SSH from the [runbook](../../docs/runbooks/root-pod4.md). Replace `<hub>`.

```sh
# On the Mac
crates/bedussi-observe/scripts/build-hub.sh
scp -P 8822 -i ~/.ssh/bedussi_pod \
  target/aarch64-unknown-linux-musl/release/bedussi-observe \
  crates/bedussi-observe/deploy/bedussi-observe.service root@<hub>:/tmp/
ssh -p 8822 -i ~/.ssh/bedussi_pod root@<hub>

# On the hub
uname -m                                    # must print aarch64
df -h /persistent                           # pick --max-total / --min-free from this
mkdir -p /persistent/bedussi-observe/bin
mv /tmp/bedussi-observe /persistent/bedussi-observe/bin/
chmod 755 /persistent/bedussi-observe/bin/bedussi-observe
/persistent/bedussi-observe/bin/bedussi-observe help   # runs at all?

# Edit ExecStart in /tmp/bedussi-observe.service now if the defaults don't fit.
# If /etc is read-only:  mount -o remount,rw /   (and remount,ro / after)
cp /tmp/bedussi-observe.service /etc/systemd/system/
systemctl daemon-reload
systemctl start bedussi-observe            # this boot only
systemctl enable bedussi-observe           # optional: also after reboots
journalctl -u bedussi-observe -f           # "found N RAW file(s)" and/or "connected to NATS"
```

To try it by hand without systemd: `/persistent/bedussi-observe/bin/bedussi-observe record`, Ctrl-C to stop.

### Undo

```sh
systemctl disable --now bedussi-observe          # stops it, removes the boot link
# If /etc is read-only:  mount -o remount,rw /
rm /etc/systemd/system/bedussi-observe.service
systemctl daemon-reload
rm -rf /persistent/bedussi-observe               # binary and progress files
rm -rf /persistent/bedussi-captures/observe      # recordings: pull them first
# mount -o remount,ro /   if you remounted
```

Nothing else on the hub is changed. Eight Sleep's units, files and the NATS stream are never touched, so there's nothing to restore there.

## How it fits with the capture toolkit

The toolkit in [`tools/capture/`](../../tools/capture/README.md) is unchanged; this program sits beside it.

- **Raw sensors.** `bedussi-observe record` replaces `capture-raw-sensors.sh` for whole nights. That script's NATS mode prints `nats sub` text, which isn't binary-safe; this program writes RAW files that `raw-sensor` reads. Its RAW-file mode copies whole files every 60 s; this program copies only complete wrappers, as they appear.
- **Output goes into the toolkit's working dir** (`/persistent/bedussi-captures/observe`), so `pull.sh` copies it to `captures/<date>/pulled/observe/` with the rest. The progress files live outside it, in `/persistent/bedussi-observe`, so a pull never resets them.
- **Stop it before pulling.** `pull.sh` deletes the files it copied, including the one being written. So: `ssh … systemctl stop bedussi-observe`, run `pull.sh`, then `ssh … systemctl start bedussi-observe`. The restart resumes where it stopped and starts a new file. (`pull.sh --keep` copies without deleting, if you'd rather not stop it.)
- **`dac.sock`.** Recording stays with `capture-frank.sh` (strace on `frank`). This program only decodes that log on the Mac after `pull.sh`, with `decode-frank`.
- On the Mac, `summary` on `pulled/observe` gives the per-night size (open question 8) and the gaps; `raw-sensor`'s `dump` example reads any single output file.

## Dependencies

| Crate | Why |
|---|---|
| `frank-proto`, `raw-sensor` | This workspace: the `dac.sock` decoder, and the RAW reader and wrapper encoder. Unchanged by this crate. |
| `signal-hook` (default features off) | Catches SIGTERM/SIGINT safely: the handler only sets an `AtomicBool`. The workspace forbids `unsafe`, and std has no signal API. Pulls in `libc`, `errno` and `signal-hook-registry`. |
| `rustix` (`fs` feature only) | `statvfs()` for the free-space floor, as a safe call. std can't report free space. On Linux it makes syscalls directly, with no C library. Pulls in `linux-raw-sys` and `bitflags` (on macOS, for tests, `libc` and `errno` instead of `linux-raw-sys`). |

Not used, on purpose: no async runtime and no NATS client crate. The NATS core protocol needed here (read `INFO`, send `CONNECT`/`SUB`/`PONG`, read `MSG`) is one short module over `std::net::TcpStream`. `async-nats` would add Tokio, TLS and JSON crates for features this program must not use. No CLI parser: about 15 flat options. No serde: the progress file is three kinds of text line.

## Verified so far

On the Mac and in Docker only:

- `cargo test -j 2 --workspace` and `cargo clippy -j 2 --workspace --all-targets -- -D warnings` pass on macOS.
- The same test binaries, built for `aarch64-unknown-linux-musl`, pass in an aarch64 Alpine container (Linux syscalls, `statvfs`, unlinked-file detection).
- Tests cover a growing file cut mid-wrapper at every step, rotation on wrapper boundaries, excluded files, resume after restart (no gaps, no repeats), a replaced file, `--skip-existing`, the disk cap (oldest first, open and foreign files kept), the cap during a run, the free-space pause, a full run stopped by the shutdown flag with every file readable, NATS against a fake server (byte-for-byte payloads, `PING`/`PONG`, no `PUB` and no `$JS.` request, refusal of a server that wants credentials, no server, drops while paused), `summary`, and `decode-frank` against the hand-written log in `tests/data/frank-strace.log`.
- The release binary against a real `nats-server` 2.10 with a JetStream `raw` stream in Docker (above), and SIGTERM ending a run with exit status 0.

Only checkable on the hub:

- Whether the Pod 4 publishes on NATS, writes RAW files, or both, with internet on; real subjects, rates and sizes.
- Whether its NATS server needs credentials or TLS, and its version.
- Whether the strace log really contains `frank`'s `dac.sock` traffic as reads and writes (not `readv`/`writev`, which the script doesn't trace), and which descriptor it is.
- The CPU (aarch64, i.MX8M Mini), free space on `/persistent`, whether `/etc` is writable, and which systemd options the hub's systemd supports (`IPAddressDeny`, `CPUQuota`, `MemoryMax`).
- Real CPU, memory and I/O use next to the stock software.
