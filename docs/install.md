# Install Bedussi on the hub

Build the hub program on your Mac and copy it to your rooted hub. It starts in **shadow mode**: Eight Sleep's software keeps running the bed while Bedussi watches and serves its state. You switch to control mode when you're ready.

> [!NOTE]
> You need a rooted hub with SSH on port 8822 first. See [Root the hub](runbooks/root-pod4.md).

## What you need

- The Bedussi repo on your Mac: `git clone https://github.com/jasoncronje/bedussi`
- Rust with the hub's target and tools:

  ```sh
  rustup target add aarch64-unknown-linux-musl
  rustup component add llvm-tools
  ```

- [Zig](https://ziglang.org) on your `PATH` (`brew install zig`). The build uses it as the C compiler.
- The SSH key from the root guide at `~/.ssh/bedussi_pod`.
- The hub's address on your network, for example `192.168.1.50`.

## 1. Tell the scripts where the hub is

```sh
echo 192.168.1.50 > tools/hub/.hub-address
```

The file is git-ignored. You can also set `HUB=...` in front of any script instead.

## 2. Build and install

```sh
tools/hub/install.sh
```

This builds `bedussi-hub` for the hub, copies it over SSH and starts it as a service. Everything goes on the hub's card, so it survives a reboot.

**You should see** `active`, then the program's first log lines.

Run the same command later to update. It keeps the mode, the hub's certificate and your paired phones.

## 3. Pair your phone

Follow [Pair the app](pair.md). In shadow mode the app shows the bed's live state, but the controls are off.

## 4. Hand the bed to Bedussi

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

After an Eight Sleep firmware update the hub comes back stock. Bedussi's folder stays on the card, so root again and rerun `tools/hub/install.sh`.
