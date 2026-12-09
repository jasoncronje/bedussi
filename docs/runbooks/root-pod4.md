# Root the Pod 4 hub (Stage 0)

One-time job: get a root shell on your own Pod 4 hub, set passwords, enable SSH on
port 8822, block firmware updates. Ends with you able to `ssh root@<hub> -p 8822`.

**The method is free-sleep's, proven on a Pod 3.** Most of the Pod-3-derived facts
below are now **verified on a real Pod 4 (2026-12-08)** — see the "Verified on Pod 4"
box. Where a fact is still Pod-3-only it says so. Go slow; when a step says
"unverified", stop and check before you act.

> ### Verified on Pod 4 hardware (2026-12-08)
> - **Board:** CONTROL BOARD REV-11, model 20500. Serial header is **J7** (14-pad
>   2×7 Tag-Connect footprint), the lower of the two pad blocks (upper is J10).
> - **Pinout (confirmed):** pin 1 = GND, pin 6 = board RX, pin 8 = board TX — same as
>   the Pod 3. With the board upright: GND = top row rightmost; TX = bottom row 4th
>   from right; RX = bottom row 3rd from right.
> - **Baud architecture:** preloader/BROM prints at a *lower* baud; **U-Boot and the
>   Linux console are at 921600** (free-sleep's screenshots show the mirror of this).
> - **macOS gotcha (important):** `screen` and `stty` silently FAIL to set 921600 —
>   they stay at a lower rate, so U-Boot reads as garbage and you can't catch
>   autoboot. You must set the real baud with the `IOSSIOSPEED` ioctl (pyserial does
>   this, or a tiny ctypes script). Once set correctly, U-Boot/kernel read clean.
> - **Flaky TX-to-board:** sending keystrokes at 921600 can corrupt a char or two.
>   Send char-by-char with ~20 ms gaps, and for anything that must be exact (the root
>   password), hash it on the Mac (`openssl passwd -6`) and push the **hash** via
>   `usermod -p`, then read `/etc/shadow` back and string-compare. Never pipe the
>   plaintext through `printf` on-device — `%`/`\` in the password get mangled.
> - `current_slot=a` confirmed; `rootfs_a` = `mmcblk0p5` (ext4). A/B layout exists.
> - Root achieved, passwords set, update units masked.
> - **SSH, big correction to Step 14:** the stock system **already runs sshd on
>   port 8822** via a socket-activated `sshd.socket` (enabled by default, survives
>   reboot). Do **not** add a custom `sshd.service` — it just fights `sshd.socket`
>   for the port and fails (255/EXCEPTION, "Address in use"). Instead just: write
>   `/etc/ssh/sshd_config` (Port 8822, `AuthorizedKeysFile /home/root/ssh/authorized_keys`,
>   `PasswordAuthentication no`), drop your pubkey in `/home/root/ssh/authorized_keys`,
>   `sync`, reboot. The stock socket picks up the config and your key. Verified:
>   after a clean reboot, `ssh -i <key> -p 8822 root@<wlan-ip>` returns `uid=0` with
>   no manual start. Wi-Fi (`wlan0`) was already joined, so the hub was reachable on
>   the LAN straight away.

Do the whole thing with the hub **unplugged from the mattress cover**. The bed does
not need to work during this. Plan for ~1 hour the first time.

---

## What can go wrong (read this first)

| Risk | How bad | Avoid it by |
|---|---|---|
| 5 V instead of 3.3 V on the FTDI | **Can kill the board.** Unrecoverable. | Set the FTDI jumper to 3.3 V and measure it (Step 2) before any wire touches the hub. |
| TX and RX swapped, or wrong pad | Nothing on screen. Harmless, just confusing. | Confirm the pinout with a multimeter (Step 4). Swapping TX/RX does no damage. |
| Connecting VCC from the FTDI | Can backfeed the board. | **Do not wire the FTDI's VCC/power pin at all.** Only GND, RX, TX. |
| Miss the autoboot interrupt window | None. Just power-cycle and retry. | Hold the interrupt key before you plug power in (Step 7). |
| `current_slot` is not `a` | Boots the wrong rootfs; your password change lands on a partition you don't boot. | Check `current_slot` (Step 8). If not `a`, firmware-reset and retry; don't proceed. |
| U-Boot can't be interrupted on current firmware | Blocks root entirely. **Unverified on Pod 4.** | If Step 7 never stops, see Step 7's fallback before forcing anything. |
| Firmware auto-updates and locks you out | Loses root, may re-lock the board. | Do Step 12 (mask updates) as soon as you have a shell; don't dawdle online. |
| Mounting rw and editing the wrong file | Can brick the rootfs. | Only run the exact commands here while `remount,rw` is active. |

Full way back to stock is at the end (Step 15). You can always get back to the stock
app.

---

## Tools and parts

- **FTDI FT232RL** USB-serial adapter with a **3.3 V / 5 V jumper**. Set to 3.3 V.
- 3 **Dupont / jumper wires** (GND, RX, TX).
- **Soldering iron + fine solder**, or a [TC2070-IDC Tag-Connect cable](https://www.tag-connect.com/product/tc2070-idc)
  if you'd rather not solder. The pads are small; soldering 3 thin wires is fine.
- **Multimeter** (continuity + DC volts).
- T10 Torx bit (the teardown screws). Have a T8/T15 handy in case.
- A Mac (these steps are macOS).

---

## Step 1 — Open the hub

1. Unplug the hub from power and from the mattress cover.
2. Flip it over. Remove the **4 Torx screws** under the rubber feet (likely T10;
   unverified exact size — if T10 doesn't bite, try T8/T15).
3. Hand on each side panel, lift the hub straight up off the bottom panel. The side
   panels are **not** attached — don't let the hub drop.
4. Slide the **left** panel down ~½ inch, pull it off. Rotate, same for the **right**.
5. Slide the **front mesh grille** down ~½ inch and off. Note how its top/bottom tabs
   sit — they're fiddly to reseat later.

**You should see:** the green **CONTROL BOARD REV-11** (model 20500). Near the right
edge is a block of small plated pads — that's the debug/JTAG header the Tag-Connect
cable targets.

**Undo:** reseat grille (tabs first, slide up), side panels, drop hub onto bottom
panel, screws, feet. Nothing is changed electrically yet.

---

## Step 2 — Set the FTDI to 3.3 V and measure it

**Do this before anything touches the hub.** 5 V can kill the board.

1. Set the FTDI's voltage jumper to **3.3 V**.
2. Plug the FTDI into the Mac. **Nothing connected to the hub yet.**
3. Multimeter to DC volts. Black probe on the FTDI's **GND**, red on **VCC / 3V3**.

**You should see:** ~3.2–3.4 V. If you see ~5 V, stop and fix the jumper. Do not
continue until it reads 3.3 V.

**Undo:** unplug the FTDI.

---

## Step 3 — Identify the debug pads

The known pinout is **from a Pod 3 board (HW F08)**, not a Pod 4. On a Tag-Connect /
2x5-style debug header the Pod 3 uses: **pin 1 = GND, pin 6 = RX, pin 8 = TX**, 3.3 V
logic, **921600 baud**. free-sleep's `docs/pod_4_teardown/2_circuit_board.png` shows
where the pad block is on the Pod 4, but **not the per-pin pinout**. So you confirm it
yourself in Step 4 — don't trust the numbers blind.

**You should see:** two pad blocks near the "8 / EIGHT SLEEP" logo, right edge of the
board. The upper one, **J10**, has 10 pads (2×5): not this one. The lower one, **J7**,
has 14 pads (2×7). It's the same J7 Tag-Connect TC2070 footprint the Pod 3 uses, so
that's the serial header.

**Best guess for the Pod 4 pads** (worked out from free-sleep's Pod 3 photo, unverified).
Pod 3 numbering is IDC-style: odd pins in one row, even pins in the other, with pin 1 at
the end that has **two** small alignment holes. On the Pod 4, with the board upright as
in free-sleep's photo, that's the **right** end of J7:

- **Pin 1 (GND):** top row, rightmost pad.
- **Pin 6 (board RX):** bottom row, 3rd pad from the right.
- **Pin 8 (board TX):** bottom row, 4th pad from the right (the middle one).

No change to undo.

---

## Step 4 — Confirm the pinout with a multimeter (before connecting the FTDI)

Do this with the **hub unplugged** and the **FTDI not connected to the hub**.

1. **Find GND.** Multimeter to continuity (beep). One probe on a known ground — a
   large metal shield can, a mounting-screw pad, or the USB/barrel connector shell.
   Touch each debug pad with the other probe. The pad that **beeps** is GND. On a
   Pod 3 that's pin 1. **Verify it's pin 1 on yours; note which pad it is.**
2. **Find TX (board output).** This is the hard one to confirm cold. Two options:
   - Measure voltage **while booting** (Step 7): with GND wired, probe candidate pads
     for a pad that idles ~3.3 V and twitches during boot. That's the board's TX.
   - Or just try the likely pad (Pod 3 pin 8) in Step 7. If you see garbage or
     nothing, swap RX/TX. **Swapping TX/RX causes no damage** — worst case is a blank
     screen.
3. **RX** is the board's input (Pod 3 pin 6). Least critical; wrong RX only means you
   can't type, you can still read.

**Record:** "GND = pad __, board TX = pad __, board RX = pad __." Write it down; you'll
re-wire later and want this.

**If the pinout differs from Pod 3:** that's an expected finding, not a failure. Note
it — it answers PHASE-1 open question #1.

No change to undo.

---

## Step 5 — Solder (or clip) the 3 wires

1. Solder a wire to each of **GND, board TX, board RX** (the pads from Step 4).
   Or seat the Tag-Connect cable on the header.
2. Wire to the FTDI: hub **GND → FTDI GND**, hub **TX → FTDI RX**, hub **RX → FTDI
   TX** (TX↔RX cross over). **Leave the FTDI VCC/power pin unconnected.**

**You should see:** three solid joints, no bridges between pads. Check continuity pad-
to-FTDI-pin with the meter; check **no** continuity between adjacent pads.

**Undo:** desolder the wires. The board is unchanged otherwise.

---

## Step 6 — Open the serial terminal on the Mac

1. FTDI plugged into the Mac (hub still **unpowered**).
2. Find the device:
   ```sh
   ls /dev/tty.usbserial-*
   ```
   **You should see:** something like `/dev/tty.usbserial-B0010NHK`. If not, the FTDI
   isn't seen — try another cable/port, or install the FTDI VCP driver.
3. Open a terminal at **921600 baud**. Use `screen` (built into macOS) or `minicom`:
   ```sh
   screen /dev/tty.usbserial-B0010NHK 921600
   ```
   (minicom: `minicom -b 921600 -o -D /dev/tty.usbserial-B0010NHK`)

**You should see:** a blank screen waiting. Nothing prints yet — the hub is off.

**Undo / quit screen:** `Ctrl-a` then `k`, then `y`. (Detach without killing:
`Ctrl-a` `d`.)

---

## Step 7 — Power on and interrupt U-Boot

1. In the serial terminal, get ready to press and **hold a key** (space, or `Ctrl-C`).
2. Plug power into the hub.
3. As soon as text scrolls, watch for **`Hit any key to stop autoboot`** and mash the
   key.

**You should see:** boot log, then a U-Boot prompt like `u-boot=>` or `=>`. That's
success.

**If you see garbage characters:** baud or TX pad is wrong. Power off, recheck 921600
and swap the TX/RX pads (Step 4/5). No damage.

**If it boots straight to Linux every time (no stop):** U-Boot interrupt may be
disabled on current Pod 4 firmware — **this is unverified and is open question #2.**
Try: hold the key *before* powering on; try `Ctrl-C` instead of space; try a fresh
power cycle. If it genuinely never stops, **do not force it** — stop here and note the
finding; rooting via U-Boot isn't available on this firmware and we'd need the
SD-card / other route. Don't continue to Step 8.

**Undo:** `reset` at the U-Boot prompt, or just unplug power.

---

## Step 8 — Check the boot slot

At the U-Boot prompt:
```sh
printenv current_slot
```

**You should see:** `current_slot=a`.

- If `current_slot=a`: good, continue.
- If it's `b` or unset: **stop.** Don't change boot args. Firmware-reset the hub
  (Step 15's reset image) and retry from Step 7, or the password you set won't be on
  the partition that boots. Whether a Pod 4 has an A/B pair (`rootfs_a` / `rootfs_b`)
  is **unverified** — this check also answers open question "is there a second root
  partition". Note what you see.

No change to undo (read-only).

---

## Step 9 — Boot to a root shell

At the U-Boot prompt, point the kernel at `rootfs_a` and start a bare shell:
```sh
setenv bootargs "root=PARTLABEL=rootfs_a rootwait init=/bin/bash"
run bootcmd
```

**You should see:** the kernel boot, ending at a root shell prompt (`#` or `bash#`),
**no login asked**. You are root because `init=/bin/bash`.

> This only sets `bootargs` for **this one boot** (it's not saved). A normal reboot
> later goes back to Eight Sleep's standard boot. That's intended.

**Undo:** `reboot -f` returns to a normal boot (you'll do this in Step 11 anyway).

---

## Step 10 — Mount the filesystems read-write

At the shell:
```sh
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev
mount -t tmpfs tmpfs /run
mount -o remount,rw /
```

**You should see:** each command returns silently (no error). If `devtmpfs` says it's
already mounted, that's fine.

> **Careful from here until reboot — the root filesystem is writable.** Only run the
> exact commands below.

**Undo:** `mount -o remount,ro /` sets it back read-only (or just reboot).

---

## Step 11 — Set passwords and reboot

```sh
passwd root
passwd rewt
sync
reboot -f
```

Choose a strong password for each; you'll type it twice. `sync` flushes to disk before
the reboot.

**You should see:** `passwd` confirm "password updated successfully" for each user,
then the hub reboots.

**Do NOT interrupt U-Boot this time** — let it boot normally.

**You should then see:** a normal login prompt over serial.

**Undo:** redo Steps 7–11 to set the password again.

---

## Step 12 — Log in and block firmware updates (do this promptly)

1. At the serial login, log in as **root** with the password from Step 11.
2. Stop and **mask only the firmware-update units** named in the plan. Leave `dac`,
   `frankenfirmware`, `capybara`, `telegraf`, `vector` **running** — the stock app
   must keep working so we can record it in Stage 2.

   ```sh
   systemctl disable --now swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
   systemctl mask swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
   ```

   > free-sleep also masks `telegraf vector frankenfirmware dac` here. **We do not.**
   > Phase 1 watches the stock software; it must stay up.

**You should see:** `Removed /etc/systemd/system/...` / `Created symlink ... /dev/null`
lines. "Unit not found" or "does not exist" for some names is OK — note which existed.

**Undo:**
```sh
systemctl unmask swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
systemctl enable --now swupdate swupdate.socket
```
(That re-enables firmware updates — only do it when going back to stock.)

---

## Step 13 — Get on Wi-Fi (if not already)

The hub needs network for the stock app and for you to SSH in. If it's already joined
your Wi-Fi from normal use, skip to Step 14.

```sh
# Replace NAME and PASSWORD. NAME appears twice.
nmcli connection add type wifi con-name NAME ifname wlan0 ssid NAME \
  wifi-sec.key-mgmt wpa-psk wifi-sec.psk "PASSWORD" ipv4.method auto ipv6.method auto
nmcli connection reload
```

Then find the hub's IP:
```sh
nmcli -g ip4.address device show wlan0
```

**You should see:** an address like `192.168.1.50/24`. Write down the IP without the
`/24` — that's `<hub>` in every capture script. Keep internet **on**; the stock app
needs it, and we only mask updates, not networking.

**Undo:** `nmcli connection delete NAME`.

---

## Step 14 — SSH on port 8822 with your key

On the **Mac**, if you don't already have a key:
```sh
ssh-keygen -t ed25519 -f ~/.ssh/bedussi_pod -C bedussi-pod
cat ~/.ssh/bedussi_pod.pub   # copy this line
```

On the **hub** (over serial), set up sshd on port 8822 with your public key. This
mirrors free-sleep's `setup_ssh.sh`; run the commands directly so you see each one:

```sh
mkdir -p /home/root/ssh

cat > /etc/ssh/sshd_config <<'EOF'
AllowUsers root rewt
AuthorizedKeysFile /home/root/ssh/authorized_keys
ChallengeResponseAuthentication no
ClientAliveCountMax 4
ClientAliveInterval 15
Compression no
ListenAddress 0.0.0.0
PasswordAuthentication yes
PermitRootLogin yes
PermitTTY yes
Port 8822
PubkeyAuthentication yes
Subsystem sftp /usr/libexec/sftp-server
UsePAM yes
EOF
chmod 600 /etc/ssh/sshd_config

# paste YOUR public key (the .pub line from the Mac) between the quotes:
echo 'ssh-ed25519 AAAA... bedussi-pod' > /home/root/ssh/authorized_keys
chmod 644 /home/root/ssh/authorized_keys

cat > /etc/systemd/system/sshd.service <<'EOF'
[Unit]
Description=OpenSSH Server
After=network.target

[Service]
ExecStart=/usr/sbin/sshd -D
Restart=always

[Install]
WantedBy=multi-user.target
EOF

mkdir -p /var/run/sshd
systemctl daemon-reload
systemctl enable --now sshd.service
systemctl status sshd.service --no-pager
```

> `PasswordAuthentication yes` is free-sleep's default. If you want key-only, set it to
> `no` **after** you've confirmed key login works.
> The path `/usr/libexec/sftp-server` is from a Pod 3; if sftp fails later, find the
> real path with `find / -name sftp-server 2>/dev/null` and fix the `Subsystem` line.

**You should see:** sshd `active (running)`.

From the **Mac**:
```sh
ssh -i ~/.ssh/bedussi_pod -p 8822 root@<hub>
```

**You should see:** a root shell on the hub, no password asked (key worked). **Now you
can unplug the FTDI and close the hub** (reverse Step 1). Everything else in Phase 1 is
over SSH.

**Undo:**
```sh
systemctl disable --now sshd.service
systemctl mask sshd.service    # optional, keeps it off
```

---

## Step 15 — Full way back to stock

Do these in order. Any one is reversible; together they undo everything above.

1. **Un-mask firmware updates** (undo Step 12):
   ```sh
   systemctl unmask swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
   systemctl enable --now swupdate swupdate.socket
   ```
2. **Turn off SSH** (undo Step 14), if you want it gone:
   ```sh
   systemctl disable --now sshd.service
   ```
3. **Firmware-reset the hub.** free-sleep's image
   `docs/pod_4_teardown/3_reset_firmware.png` shows the reset. This restores stock
   firmware and wipes the password/SSH changes. Follow that image.
4. **Remove the pod from your Eight Sleep account** in the app, then **add it back as a
   new pod**. (If you reset first, just re-add it.)
5. Reassemble the hub (reverse Step 1) and plug it back into the cover.

The hub is now stock. The only physical trace is the soldered wires; desolder them or
leave them — they do nothing when nothing's connected.

---

## After Step 14: you're ready for Stage 1

Run the inventory from the Mac:
```sh
tools/capture/inventory.sh <hub>
```
See `tools/capture/README.md` for the rest of the capture flow.
