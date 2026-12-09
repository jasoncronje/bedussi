---
title: Bedussi
---

![Bedussi: sleep on your own network. Local control for the Eight Sleep Pod.](brand/banner.png)

Bedussi replaces the Eight Sleep Pod software with a program on the Pod's own hub and a native iPhone app. The bed runs at home: no cloud, no account, no subscription, no telemetry.

> **Warning:** Bedussi needs root on the hub, which means opening it and using its serial console. That likely voids your warranty. It is built for one bed (a Pod 4 hub with a Pod 5 Base) and comes with no support. To undo it, reset the firmware and set the Pod up again in the Eight Sleep app.

Source code: [github.com/jasoncronje/bedussi](https://github.com/jasoncronje/bedussi)

## Start here

1. [Root the Pod 4 hub](runbooks/root-pod4.md)
2. [Hub API and its two modes](API.md)
3. Pair the app with `tools/hub/pair.sh` from the repo.

## Plan

- [Product requirements (PRD)](PRD.md)
- [Phase 1: root, monitor, log, capture](PHASE-1.md)
- [Deferred from v1](DEFERRED.md)

## How it works

- [Decoded protocols](PROTOCOLS.md)
- [Research notes](RESEARCH.md)
- [Presence detection](PRESENCE.md)
- [Sleep sessions](SESSIONS.md)
- [Tap gestures](TAPS.md)
- [Daily prime notes](notes/daily-prime.md)

## Credits

Bedussi builds on the protocol work and root method of [free-sleep](https://github.com/throwaway31265/free-sleep). It is an independent project, not affiliated with or endorsed by Eight Sleep. Eight Sleep and Pod are trademarks of their owner. MIT licensed.
