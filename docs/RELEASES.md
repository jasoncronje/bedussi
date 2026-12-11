# Releases and updates

How the hub program is released, installed and updated (PRD 5.12, 5.13).
The app side of an update is in [API.md](API.md#updates).

## In short

- Releases are on [GitHub Releases](https://github.com/jasoncronje/bedussi/releases), built and signed by `.github/workflows/hub-release.yml`.
- Each release is two files: the static binary `bedussi-hub-<version>-aarch64-unknown-linux-musl` and `manifest.json`, which names it by size and SHA-256 and carries an ed25519 signature.
- The hub has the public key built in and checks every release before installing it. The phone (or the Mac) downloads; the hub never goes online.
- The hub keeps the previous binary and goes back to it by itself if the new one does not come up within 90 seconds.

## Channels and versions

| Channel | Version | Published | Who gets it |
|---|---|---|---|
| **stable** | `0.2.0` | by pushing tag `v0.2.0`; a normal GitHub release, marked latest | every hub (default) |
| **nightly** | `0.3.0-nightly.20261210` | every night when main changed something that goes into the hub; a GitHub prerelease; the newest 5 kept | hubs set to nightly |

A nightly is a pre-release of the next minor version after the newest stable, so it sorts after the stable it was built on and before the next one (semver order: `0.2.0 < 0.3.0-nightly.20261210 < 0.3.0-nightly.20261211 < 0.3.0`). A second nightly on one day gets `.2`. A hub on nightly takes whichever is newer, a nightly or a stable.

Local builds (`tools/hub/install.sh --dev`) report `<crate version>-dev.g<commit>`, which belongs to no channel.

The hub stores its channel (`GET`/`POST /v1/update/channel`); every phone sees the same one. A stable hub refuses a nightly (change the channel first); a nightly hub takes a stable too, as the line above says. Installing from the Mac sets the channel to the release's.

## The manifest

```json
{
  "schema": 1,
  "name": "bedussi-hub",
  "version": "0.3.0-nightly.20261210",
  "channel": "nightly",
  "target": "aarch64-unknown-linux-musl",
  "file": "bedussi-hub-0.3.0-nightly.20261210-aarch64-unknown-linux-musl",
  "size": 4784360,
  "sha256": "<64 hex>",
  "commit": "<git sha>",
  "published": "2026-12-10T10:17:00Z",
  "minAppVersion": "0.1.0",
  "notes": "Nightly build of main at ...",
  "keyId": "6baf337a0aa36179",
  "signature": "<128 hex>"
}
```

- `minAppVersion`: the oldest app (`CFBundleShortVersionString`) that can drive this hub. It comes from `[package.metadata.bedussi] min-app-version` in `crates/bedussi-hub/Cargo.toml`; raise it when the API changes in a way older apps can't handle.
- `signature`: ed25519 over these lines, UTF-8, each ending in `\n`:

  ```text
  bedussi-release-v1
  schema=1
  name=bedussi-hub
  version=...
  channel=...
  target=...
  file=...
  size=...
  sha256=...
  commit=...
  published=...
  minAppVersion=...
  keyId=...
  ```

  Everything but `notes` is signed. A value with a line break is invalid.
- Unknown fields are ignored; an incompatible change bumps `schema`.
- `keyId` is the first 8 bytes of SHA-256 of the public key, hex. Trusted keys: `TRUSTED_KEYS` in `crates/bedussi-release/src/lib.rs`.

`crates/bedussi-release` implements all of this once, for the hub, CI and the Mac. Its CLI: `bedussi-release keygen | sign | verify | nightly-version | stable-version | newest`.

## Cutting a stable release

1. Set `version` in `crates/bedussi-hub/Cargo.toml` to the new version and commit to main.
2. Optional: write `docs/releases/<version>.md` for the release notes. AI-drafted notes start with the disclosure banner.
3. Tag and push: `git tag v0.2.0 && git push origin v0.2.0`.

The workflow checks the tag matches the crate version, runs the tests, builds, signs, checks the signature against the built-in key and publishes. Without a notes file the release links to its tag.

## Nightlies

- Scheduled at 10:17 UTC. Runs only while the repository variable `HUB_NIGHTLY` is `on` (Settings → Secrets and variables → Actions → Variables).
- Skipped when nothing under `crates/`, `Cargo.toml`, `Cargo.lock`, `tools/hub/_build.sh` or `tools/hub/zigcc` changed since the last nightly. The notes list those commits.
- **Actions → Hub release → Run workflow** builds one by hand. With "dry run" (the default there) it builds, signs and checks, and keeps the files as a workflow artifact for 7 days without publishing anything. "Force" builds even when nothing changed.

## The signing key

- The private key is the `HUB_SIGNING_KEY` Actions secret: hex PKCS#8, one line, made with `bedussi-release keygen`. The owner keeps an offline copy. It is never in the repo or a log.
- **Lost key:** make a new one, add it to `TRUSTED_KEYS`, and put that build on each hub from the Mac (`tools/hub/install.sh --dev`). Releases signed with the new key install from then on.
- **Rotation:** add the new key to `TRUSTED_KEYS`, release (signed with the old key) and let hubs update, then switch the secret to the new key and drop the old one from `TRUSTED_KEYS` in a later release.

## Installing from the Mac (PRD 5.12)

```sh
tools/hub/install.sh 0.2.0      # a signed release
tools/hub/install.sh latest     # the newest stable
tools/hub/install.sh nightly    # the newest nightly (or stable, if newer)
RELEASE_DIR=~/Downloads/bedussi-0.2.0 tools/hub/install.sh   # files at hand
tools/hub/install.sh --dev      # this checkout, unsigned (also the default)
```

For a release, the Mac downloads both files (unless `RELEASE_DIR` is set), checks them with `bedussi-release verify`, installs the boot units (`persist_hub`), copies both over SSH and runs the new binary's `install`, which checks again and switches the same way an app update does. It then waits for the result and shows a pairing QR if no phone is paired yet. The hub needs no internet.

The first update of a hub from a build older than this pipeline must come from the Mac: older builds have no update API.

## On the hub: switch, confirm, roll back

Files are under `/persistent/bedussi` (on the card, see [notes/storage.md](notes/storage.md)):

| Path | What |
|---|---|
| `bin/bedussi-hub` | the binary systemd runs |
| `bin/bedussi-hub.previous` | the one before it |
| `bin/bedussi-hub.failed` | the last one rolled back |
| `update/package` | an uploaded binary, not installed yet |
| `update/versions.json` | current and previous version |
| `update/pending.json` | a switch not confirmed yet |
| `update/last.json` | how the last switch ended |
| `update/channel` | `stable` or `nightly` |
| `update/bedussi.db.backup` | the database as one version left it |
| `update/db-backup.json` | which version that was |
| `update/restore-db.json` | a rollback's request to put it back |

1. **Check.** The manifest's signature against the built-in keys; the package's size and SHA-256 (hashed again on the hub) against the manifest; name, target and channel.
2. **Back up.** The database (`bedussi.db`) is copied with `VACUUM INTO` to `update/bedussi.db.backup`, tagged with the running version. If the copy fails, the update is refused.
3. **Switch.** The running binary becomes `.previous`, the package becomes `bin/bedussi-hub`, and `pending.json` records the switch.
4. **Guard.** A transient systemd unit (`bedussi-update-guard-*`) runs `bedussi-hub guard`, from the previous binary when it has one. It waits 2 s for the API reply to go out, restarts `bedussi-hub.service` and watches.
5. **Confirm.** The new binary, after 15 s of serving with its listener answering, confirms itself: `last.json` says `installed`.
6. **Roll back.** If no confirmation comes within 90 s, or the service restarts twice, the guard moves the new binary to `.failed`, puts the previous one back and restarts. `last.json` says `rolledBack` with the reason.

The confirmation and the guard both claim `pending.json` by renaming it; only one can win. A crash loop with no guard running (a power cut mid-update) hits the unit's start limit (5 starts in 2 minutes), and `bedussi-rollback.service` does the same rollback and starts the hub at once. With nothing to roll back it waits a minute and starts the hub again, for as long as the crash loop lasts ([notes/crash-recovery.md](notes/crash-recovery.md)).

A manual rollback (`POST /v1/update/rollback`) swaps the current and previous binaries under the same guard, so going back can be undone the same way if the older one no longer starts.

**The database on a rollback.** Every rollback, automatic or manual, asks for the backup back. The version gone back to swaps it in at its next start, before it opens the database, if the backup is tagged with its own version; the database it replaces becomes the backup. So undoing a rollback brings the newer database back too.

**The bed is safe throughout.** A restart of the hub leaves `frank` running; the bed keeps its last setting until the hub is back (PRD 5.10). A failed update never switches the bed off.

## Limits

- Only the binary updates from the phone. The boot units in `tools/hub/boot` (and `bedussi-recover.sh` beside them) change only through the Mac installer.
- A rollback puts back the database as it was just before the update. What the newer version recorded since then (presence buckets) is not in it; it stays in the backup slot until the next update replaces it.
- Only the version gone back to restores the database, so it needs this code: a rollback to 0.1.0 keeps the newer database. Until every hub is past 0.1.0, versions must keep reading what newer ones wrote, or say so in the notes.
- One database backup is kept, about the size of `bedussi.db` (up to ~60 MB at 30 days of buckets), plus a second copy for a moment during a backup or restore.
- One level of previous version is kept.
