<p align="center"><a href="https://bedussi.app/"><img src="docs/brand/banner.png" alt="Bedussi. Your bed. Your rules. Local control for the Eight Sleep Pod." width="100%"></a></p>

<p align="center"><a href="https://bedussi.app/">Try the demo</a> · <a href="https://bedussi.app/docs/">Documentation</a> · <a href="https://bedussi.app/docs/install/">Installation guide</a></p>

Bedussi runs your Eight Sleep Pod on its own hub. Control each side’s temperature, nightly routine and alarms from iPhone, Android or the web. The bed runs at home without a cloud service, account or subscription. Bedussi sends no telemetry.

> [!WARNING]
> Bedussi needs root on the hub, which means opening it and using its serial console. That likely voids your warranty. It is built for one bed (a Pod 4 hub with a Pod 5 Base) and comes with no support. To undo it, reset the firmware and set the Pod up again in the Eight Sleep app.

## Why

The Pod is a good bed run from someone else's servers. Bedussi keeps the hardware and moves the software home:

- **Local.** The hub runs the bed and keeps its data. Bedussi sends nothing off your network.
- **Paired, not open.** Phones pair by QR code. Every request is encrypted and pinned to the hub's certificate, and unpaired devices are refused.
- **Small.** One Rust program on the hub, instead of several runtimes.
- **Safe to stop.** If Bedussi stops, the bed keeps its current state. Eight Sleep's software can be put back with one script.

## What works today

- **Temperature per side**, from −10 to +10, with on, off and priming.
- **Profiles that run the night on the hub:** bedtime, night and dawn temperatures for each side, or one sleeper across both.
- **Vibration alarms** on the hub.
- **The iPhone app**, paired with the real hub and following it live. It works in light and dark mode and supports the unfolded Duo display.
- **Shadow mode**, where Eight Sleep's software still runs the bed and Bedussi only watches. This is useful for trying it out before taking over.

## Coming in v1

- Base control (head and feet angles, presets) and the speaker (soundscapes, alarm sounds).
- Nightly metrics: time in bed, heart rate, breathing rate and bed temperature, all labelled uncalibrated.
- Signed releases with rollback, installed from the app.
- Home Assistant integration, through HACS ([setup](docs/HOME-ASSISTANT.md)).

The full plan is in [docs/PRD.md](docs/PRD.md). What waits until later, and why, is in [docs/DEFERRED.md](docs/DEFERRED.md).

## How it fits together

| Part | Where | What it does |
|---|---|---|
| `crates/bedussi-hub` | Pod hub | Runs the bed and serves the app's API over HTTPS |
| `ios/` | iPhone | The SwiftUI app and `BedussiKit` |
| `crates/*-proto`, `stm32-frame`, `raw-sensor` | both | Decoders for the Pod's protocols, tested against recorded traffic |
| `tools/` | Mac | Pairing, takeover and restore, and night recording |

## Start here

1. Root the hub: [docs/runbooks/root-pod4.md](docs/runbooks/root-pod4.md).
2. Read the hub API and its two modes: [docs/API.md](docs/API.md).
3. Pair the app with `tools/hub/pair.sh`.

Already running free-sleep? See [Moving from free-sleep](docs/migrating-from-free-sleep.md): no rooting, one script that brings your schedules and sleep history along, and a way back.

Want an AI coding agent to do it with you, hands free? See [Install, With an AI coding agent](docs/install.md#with-an-ai-coding-agent-recommended).

## Credits

Bedussi builds on the protocol work and root method of [free-sleep](https://github.com/throwaway31265/free-sleep).

Bedussi is an independent project. It is not affiliated with or endorsed by Eight Sleep. Eight Sleep and Pod are trademarks of their owner.

## License

MIT. See [LICENSE](LICENSE).
