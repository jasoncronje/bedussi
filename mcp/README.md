# @bedussi/mcp

A local [MCP](https://modelcontextprotocol.io) server for the Bedussi hub. It lets an assistant such as Claude Code read the bed's state and, when you ask, control it: temperature, power, naps, alarms, the adjustable Base and the Base speaker.

It runs on your computer over stdio and talks straight to the hub on your network through the hub's `/v1` API ([docs/API.md](../docs/API.md)), using the shared client in [`hub-client/`](../hub-client/README.md). Nothing goes through the internet.

> [!WARNING]
> The bed-control tools act on the real bed immediately: a side heats or cools, an alarm vibrates, the Base moves. Your MCP client should ask before running them (they are marked `destructiveHint`); don't allow them without asking.

## Install

Node 22 or later.

```sh
cd mcp
npm install
npm link            # optional: puts `bedussi-mcp` on your PATH
```

The TypeScript runs through [tsx](https://tsx.is), so there is no build step. Without `npm link`, use `node /path/to/bedussi/mcp/bin/bedussi-mcp.js` wherever this page says `bedussi-mcp`.

## Pair

The server pairs with the hub like a phone does, and gets its own token.

1. On the Mac that installed the hub, run `tools/hub/pair.sh`. It prints a `bedussi://pair?...` URL and a line like `Address 192.168.1.50:8790 · code 123456 · check A1B2 C3D4`. The code works once, for 10 minutes. (Or make a code from a paired phone.)
2. Pair with the URL (quote it; it has `&` in it):

   ```sh
   bedussi-mcp pair 'bedussi://pair?host=192.168.1.50&port=8790&fp=...&code=...&name=eight-pod'
   ```

   Or by hand, with the address and the 6-digit code. The server shows the hub's certificate check; pair only if it matches the one `pair.sh` printed:

   ```sh
   bedussi-mcp pair 192.168.1.50 123456                    # asks you to confirm the check
   bedussi-mcp pair 192.168.1.50 123456 --check "A1B2 C3D4"
   ```

3. `bedussi-mcp status` checks the pairing. The hub lists this client as `MCP (<your computer's name>)` among its devices.

The pairing (address, certificate fingerprint, token, hub name) is stored in `~/.config/bedussi/mcp.json` with mode 600 (or `$XDG_CONFIG_HOME/bedussi/mcp.json`; set `BEDUSSI_MCP_CONFIG` for another path). The server refuses the file if other users can read it.

`bedussi-mcp unpair` removes this client from the hub (its token stops working at once) and deletes the file. `--local` only deletes the file. A phone can also remove it from the hub's device list.

## Add it to Claude Code

```sh
claude mcp add bedussi -- bedussi-mcp
# without npm link:
claude mcp add bedussi -- node /path/to/bedussi/mcp/bin/bedussi-mcp.js
```

Add `--scope user` to have it in every project. Other MCP clients run the same command over stdio.

## Tools

Levels are the hub's: -100 (coldest) to 100 (warmest), the iOS app's -10..+10 times 10. Temperatures come back in °C and °F. Times are in the bed's time zone.

**Read only**

| Tool | What |
|---|---|
| `get_health` | Hub name, version and mode (control or shadow) |
| `get_state` | Both sides (power, levels, temperatures, in bed, schedule stage, Cool fast, next alarm), water, room, ringing alarms, elevation, audio |
| `list_profiles` | Sleep profiles, enabled bedtime routines by evening, levels, alarms, Base presets and audio timers |
| `list_alarms` | Every alarm, the next per side, and what rings now |
| `list_sounds` | Soundscapes and alarm tones |
| `list_elevation_presets` | The Base's presets |

The resource `bedussi://state` holds the same summary as `get_state`.

**Act on the bed** (each maps to one `POST /v1/commands`)

| Tool | Command | Input |
|---|---|---|
| `set_side_temperature` | `setLevel` | side (left, right, both), level -100..100 |
| `set_side_power` | `setPower` | side, on |
| `cool_fast` | `coolFast` | side, minutes 1-240 |
| `start_nap` / `cancel_nap` | `startNap` / `cancelNap` | profile (name or id), minutes 1-240 |
| `set_profile_paused` | `saveProfile` | profile, paused |
| `set_alarm` | `saveProfile` | profile, alarm id, enabled, time `HH:MM`, days |
| `stop_alarm` | `stopAlarm` | alarm id (optional: all) |
| `snooze_alarm` | `snoozeAlarm` | alarm id, minutes 1-30 |
| `move_base` | `moveBase` | head 0-45, feet 0-20 |
| `apply_elevation_preset` | `moveBase` | preset name or id |
| `play_sound` / `stop_sound` | `playSound` / `stopSound` | soundscape id, minutes 1-720 |
| `set_volume` | `setVolume` | 0-100 |

Temperature, power, naps, Cool fast and alarm commands need control mode; in shadow mode the hub answers 409 and the tool says so. Base and speaker work in either mode. `set_alarm` and `set_profile_paused` save the profile exactly as the hub returned it, with only that field changed; creating and deleting profiles and alarms is left to the app.

Errors come back as tool errors in one sentence (hub refused, can't reach the hub, token revoked, certificate changed), not stack traces.

## Security

- **Pinning.** The hub's certificate is self-signed. Every connection goes through an undici `Agent` that skips CA validation only together with a check that the SHA-256 of the peer's leaf certificate (DER) equals the pinned fingerprint; a mismatch closes the connection before any request is sent. TLS session reuse is off so every connection shows its certificate, and plain HTTP is refused. The fingerprint comes from the pairing URL, or, for a short code, from a probe you confirm against `pair.sh`'s check.
- **Token.** Kept only in the 600 config file. Remove the client from the hub to revoke it.
- **Local only.** stdio, no listening port.

## Develop

```sh
npm run typecheck
npm test
```

Tests cover the tool handlers against a fake hub, the pin check (including a throwaway self-signed TLS server made with `openssl`), and the config file.
