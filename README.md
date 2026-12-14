<p align="center"><a href="https://bedussi.app/"><img src="docs/brand/banner.png" alt="Bedussi. Your bed. Your rules. Local control for the Eight Sleep Pod." width="100%"></a></p>

Run your Eight Sleep Pod on your own network. Set each side’s temperature, nightly routine and vibration alarms from iPhone, Android or the web.

**No cloud. No account. No subscription. Open source.**

[Try the demo](https://bedussi.app/) · [Get started](https://bedussi.app/docs/install/) · [Why switch from Free Sleep?](#why-switch-from-free-sleep)

<p align="center">
  <a href="docs/media/ios/bed.webp"><img src="docs/media/ios/bed.webp" width="26%" alt="iPhone bed controls with cooling set to −4, tonight’s temperatures and Base presets"></a>&nbsp;
  <a href="docs/media/ios/sleep.webp"><img src="docs/media/ios/sleep.webp" width="26%" alt="iPhone sleep summary with 7 hours and 45 minutes in bed, heart rate and movement"></a>&nbsp;
  <a href="docs/media/ios/alarms.webp"><img src="docs/media/ios/alarms.webp" width="38%" alt="iPhone Duo alarms for weekdays at 6:30 AM and weekends at 8:30 AM"></a>
  <br>
  <sub>iPhone and iPhone Duo · Demo data</sub>
</p>

<details>
<summary>More screenshots</summary>

<p align="center">
  <a href="docs/media/ios/duo-bed.webp"><img src="docs/media/ios/duo-bed.webp" width="34%" alt="iPhone Duo bed controls with cooling, tonight’s temperatures and Base presets"></a>&nbsp;
  <a href="docs/media/ios/duo-sleep.webp"><img src="docs/media/ios/duo-sleep.webp" width="34%" alt="iPhone Duo sleep summary with 7 hours and 45 minutes in bed, heart rate and movement"></a>&nbsp;
  <a href="docs/media/ios/alarm-editor.webp"><img src="docs/media/ios/alarm-editor.webp" width="23%" alt="iPhone weekday alarm at 6:30 AM with chimes, gradual vibration and 30 minutes of warming"></a>
</p>

</details>

## Sleep on your own terms

- **Two sleepers, two routines.** Fall asleep cool and wake up warm. Your partner sets their own temperatures for bedtime, night and dawn.
- **Let your partner sleep in.** Set a quiet vibration alarm on your side of the bed.
- **Dead phone? Your alarm still works.** The Pod runs your routines and alarms on its own, even when the internet goes down.
- **Settle in for the night.** Raise the Base to read, return to your favorite sleep position and choose a soundscape.
- **Automate bedtime.** Have [Home Assistant](docs/HOME-ASSISTANT.md) turn off the lights once you’re both in bed.

## Built to run on your Pod

One 4.6 MB program runs the bed. Once you finish setup, you can shut down your computer. Your data stays on the hub and Bedussi sends no telemetry.

- **You decide who has access.** Pair each phone with a one-time QR code. Revoke one phone’s access without reconnecting the others.
- **Try it before you switch.** Shadow mode shows live readings while Eight Sleep still runs the bed.
- **A bad update rolls back automatically.** The hub verifies each update’s signature. If the new version fails to start within 90 seconds, the hub restores the previous version.
- **Switch back to Eight Sleep.** One command hands control back. A factory firmware reset restores the stock software and removes root access. [Recovery guide](docs/install.md#undo)

## Why switch from Free Sleep?

Free Sleep made it possible to run the Pod locally. Bedussi builds on that work with phone apps and routines that control the whole bed.

At 10:30 on weeknights, have the Pod cool your side, raise the Base to your reading position and play ocean sounds for 30 minutes. On weekends, start an hour later.

Each sleeper can get their own alarm notifications. Tap **Stop** or **Snooze** on your phone when your side starts vibrating.

### What comes with each project

| | [Free Sleep](https://github.com/throwaway31265/free-sleep) | Bedussi |
| --- | --- | --- |
| Controls | Mobile and desktop web app | Native iPhone app, Android app and web app |
| Access | Open the Pod’s local web address | Pair each phone by QR code and revoke access individually |
| Bedtime | Temperature schedules and vibration alarms | Per-sleeper routines, vibration alarms and custom wake-up sounds |
| Base and speaker | No built-in controls documented | Save Base positions and put soundscapes on a sleep timer |
| Quick changes | Adjust the temperature or schedule | Take a 20-minute nap or cool your side for 30 minutes without editing your schedule |
| Integrations | [REST API](https://github.com/throwaway31265/free-sleep/blob/main/server/API.md) | [HTTPS API with live updates](docs/API.md), [Home Assistant](docs/HOME-ASSISTANT.md) and a [local MCP server](mcp/README.md) |
| Updates | [Restores a backup if installation fails](https://github.com/throwaway31265/free-sleep/blob/main/scripts/update.sh) | [Verifies signed updates](docs/RELEASES.md) and rolls back if the new version fails to start within 90 seconds |

**Storage health is in development.** Bedussi can show wear on the Pod’s storage chip (eMMC). Supported hubs also report daily writes and warn when spare blocks run low.

**Try it without starting over.** On a Pod 4, preview how your schedules and alarms will transfer and choose whether to import your sleep history. The migration script keeps your Free Sleep setup intact so you can switch back without reopening the hub.

[See what carries over and how to switch back](https://bedussi.app/docs/migrating-from-free-sleep/)

## Get started

> [!WARNING]
> Bedussi was built for a Pod 4 hub with a Pod 5 Base. A fresh install requires opening the hub and using its serial console to get root access. This likely voids your warranty. Incorrect wiring can permanently damage the hub. Bedussi comes without support.

[Installation guide](https://bedussi.app/docs/install/) · [Pair your phone](docs/pair.md) · [Read the docs](https://bedussi.app/docs/)

<details>
<summary>For developers</summary>

Build your own controls with the [local HTTPS API](docs/API.md) or connect an assistant through the [MCP server](mcp/README.md).

| Directory | What it contains |
| --- | --- |
| [`crates/bedussi-hub`](crates/bedussi-hub) | Rust controller and HTTPS API |
| [`ios`](ios) | Native iPhone app and BedussiKit |
| [`expo`](expo) | Android and web apps |
| [`hub-client`](hub-client) | Shared TypeScript client |
| [`tools/hub`](tools/hub) | Installation, pairing and recovery scripts |

[Release process](docs/RELEASES.md) · [Roadmap](docs/PRD.md) · [Deferred features](docs/DEFERRED.md)

</details>

## Credits

Bedussi builds on the protocol work and root method of [free-sleep](https://github.com/throwaway31265/free-sleep).

Bedussi is an independent project. It is not affiliated with or endorsed by Eight Sleep. Eight Sleep and Pod are trademarks of their owner.

## License

MIT. See [LICENSE](LICENSE).
