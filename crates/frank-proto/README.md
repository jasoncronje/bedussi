# frank-proto

The `dac.sock` protocol between the Eight Sleep hub software and `frank`, the process that drives the Pod's pumps, heaters and sensors. See `docs/RESEARCH.md` section 5 for the protocol notes this crate implements.

No dependencies. No async runtime. No I/O beyond `std::io`, except the fake peer, which uses `std::os::unix::net`.

## What's in it

| Module | What |
|---|---|
| `framing` | Requests `<number>\n<argument>\n\n`, replies up to `\n\n`. A push decoder with no I/O, and a reader over any `std::io::Read`. |
| `command` | Every known command number (0 to 14, 16 to 18) as a typed enum, plus `Unknown` for anything else. `Request` is the lossless wire form. |
| `status` | The `DEVICE_STATUS` reply: per-side levels and timers, cover label, water level, priming, settings, tap counters. Unknown keys are kept. |
| `payload` | The alarm and settings CBOR maps, hex-wrapped. Unknown keys are kept. |
| `cbor`, `hex` | Small codecs for the payloads. |
| `level` | Level to °F/°C and back, durations, sides, Pod model from the labels. |
| `client` | `FrankConnection`: send a command, read its reply, over any `Read + Write`. |
| `capture` | Decode one direction of recorded `dac.sock` traffic into requests or replies, with stream offsets, and pair them up. |
| `fake` | Feature `fake`. A fake `frank` that connects to a Unix socket and keeps state. |

Use the fake from another crate's tests:

```toml
[dev-dependencies]
frank-proto = { path = "../frank-proto", features = ["fake"] }
```

## Verified, unverified

Everything here comes from reading free-sleep's code. Nothing has been checked against a real hub. In particular:

- Reply contents for every command except `DEVICE_STATUS` are unknown, so `Response` is raw bytes and the fake's reply (`ok`) is a placeholder.
- The arguments of commands free-sleep never sends (`HELLO`, `SET_TEMP`, `SET_ALARM`, `RESET`, `FORCE_RESET`, `FORMAT`, `ALARM_SOLO`, `STOP_PRIME`) are unknown, so they carry raw bytes.
- What `tt` in the alarm payload means to `frank`, and whether `du` must be at least 10, are unknown. free-sleep sends the current time and clamps `du` to 10 itself.
- The key order of a real `DEVICE_STATUS` reply is unknown. Parsing doesn't depend on it.
- The Pod 5 label thresholds are a guess in free-sleep.

## Credit

The protocol details (command numbers, framing, status keys, payload keys, level formula, model detection) come from [free-sleep](https://github.com/throwaway31265/free-sleep), MIT licensed, read at commit `e517213`. No code was copied; it is TypeScript and this is a Rust rewrite of the same behaviour.

opensleep (GPL-3.0) was not used.
