---
title: Bedussi
description: Local control for the Eight Sleep Pod. No cloud, no account, no subscription.
template: splash
hero:
  tagline: Sleep on your own network. Bedussi runs the Eight Sleep Pod from its own hub and a native iPhone app. No cloud, no account, no subscription, no telemetry.
  image:
    file: ./brand/banner.png
  actions:
    - text: Root the hub
      link: /bedussi/docs/runbooks/root-pod4/
      icon: right-arrow
    - text: Read the plan
      link: /bedussi/docs/prd/
      variant: minimal
    - text: View on GitHub
      link: https://github.com/jasoncronje/bedussi
      icon: external
      variant: minimal
---

> **Warning:** Bedussi needs root on the hub, which means opening it and using its serial console. That likely voids your warranty. It is built for one bed (a Pod 4 hub with a Pod 5 Base) and comes with no support. To undo it, reset the firmware and set the Pod up again in the Eight Sleep app.

## Why

- **Local.** The hub runs the bed and keeps its data. Bedussi sends nothing off your network.
- **Paired, not open.** Phones pair by QR code. Every request is encrypted and pinned to the hub's certificate.
- **Small.** One Rust program on the hub, instead of several runtimes.
- **Safe to stop.** If Bedussi stops, the bed keeps its current state. Eight Sleep's software can be put back with one script.

## Start here

1. [Root the Pod 4 hub](runbooks/root-pod4.md)
2. [Hub API and its two modes](API.md)
3. Pair the app with `tools/hub/pair.sh` from the repo.

## Credits

Bedussi builds on the protocol work and root method of [free-sleep](https://github.com/throwaway31265/free-sleep). It is an independent project, not affiliated with or endorsed by Eight Sleep. Eight Sleep and Pod are trademarks of their owner. MIT licensed.
