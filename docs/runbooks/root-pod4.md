# Root the Pod 4 hub

Get a root shell on your own Pod 4 hub over its serial console, set the passwords, block firmware updates and turn on SSH. When you finish, `ssh -p 8822 root@<hub>` logs you in with your key.

This is a one-time job. Plan for about an hour the first time. The method is [free-sleep's](https://github.com/throwaway31265/free-sleep), first proven on a Pod 3. Every step below was verified on a real Pod 4 (Control Board REV-11, HW G09) on 2026-12-08, unless it says otherwise.

> [!CAUTION]
> Opening the hub and using its serial console likely voids your warranty. Use **3.3 V** only: 5 V on the serial adapter can kill the board for good.

Keep the hub **unplugged from the mattress cover** the whole time. The bed doesn't need to work while you do this.

## With an AI coding agent (recommended)

An AI coding agent can drive this whole guide for you: it runs the serial console and every command, and tells you what to do with your hands, one step at a time. It stops at each risky step until you confirm, and carries on to install Bedussi and pair your phone.

Open an AI coding agent that can run commands on your Mac (Claude Code, Codex or similar) in an empty folder and paste this:

```text
Install Bedussi on my Eight Sleep Pod hub. Clone
https://github.com/jasoncronje/bedussi if it isn't here yet, then follow
docs/agent-runbook.md exactly. I do the physical steps; you run everything
else and tell me what to do one step at a time.
```

> [!CAUTION]
> The agent can't see the board. Measure **3.3 V** on the serial adapter yourself and never wire its VCC pin: either mistake can kill the hub for good.

You still need everything in [What you need](#what-you-need) below. The agent follows the [agent runbook](../agent-runbook.md). To do it yourself, carry on below.

## Before you start

Check [Compatibility](../compatibility.md) first: only the Pod 4 has been tested.

### What you need

- **FTDI FT232RL** USB-serial adapter with a 3.3 V / 5 V jumper.
- **3 jumper wires** for GND, RX and TX.
- A **soldering iron** and fine solder, or a [TC2070-IDC Tag-Connect cable](https://www.tag-connect.com/product/tc2070-idc) if you'd rather not solder.
- A **multimeter** with continuity and DC volts.
- A **T20 Torx** bit.
- A **Mac** with Python 3. The commands below are for macOS.

### What can go wrong

Worst first. Only the red rows can do lasting damage; take your time on those steps. Everything else you can undo.

| Severity | Risk | What happens | How to avoid it |
|---|---|---|---|
| <span class="risk fatal">🔴 Fatal</span> | 5 V instead of 3.3 V on the FTDI | Kills the board | [Step 2](#2-set-the-ftdi-to-33-v-and-measure-it): set the jumper to 3.3 V and measure it before any wire touches the hub. |
| <span class="risk fatal">🔴 Fatal</span> | Wiring the FTDI's VCC pin | Can backfeed and damage the board | [Step 4](#4-solder-the-wires): wire only GND, RX and TX. Leave VCC unconnected. |
| <span class="risk serious">🟠 Serious</span> | Editing files while `/` is writable | Can break the root filesystem, so the hub won't boot | [Steps 10](#10-make-the-filesystem-writable) and [11](#11-set-the-passwords): run only the exact commands given. |
| <span class="risk minor">🟡 Redo</span> | Booting the wrong slot | Your password lands on a partition that doesn't boot | [Step 8](#8-check-the-boot-slot): check `current_slot` before you change anything. |
| <span class="risk minor">🟡 Redo</span> | Firmware update while rooted | Undoes root, passwords and SSH | [Step 12](#12-block-firmware-updates): block updates as soon as you have a shell. If one gets through, redo steps 7 to 14. |
| <span class="risk none">🟢 Harmless</span> | TX and RX swapped | Blank or garbled screen | [Step 4](#4-solder-the-wires): swap the two wires and try again. |
| <span class="risk none">🟢 Harmless</span> | Missing the autoboot window | Normal boot | [Step 7](#7-interrupt-u-boot): power-cycle and try again. |

Every step has an **Undo**. [Step 15](#15-go-back-to-stock) takes the hub all the way back to stock.

## 1. Open the hub

1. Unplug the hub from power and from the mattress cover.
2. Flip it over, peel off the rubber feet and remove the **4 T20 Torx screws** under them.
3. With a hand on each side panel, lift the hub straight up off the bottom panel. The side panels aren't attached, so don't let the hub drop.
4. Slide the **left** panel down about 1 cm and pull it off. Turn the hub around and do the same with the **right** panel.
5. Slide the **front mesh grille** down about 1 cm and off. Note how its tabs sit: they're fiddly to put back.

![Underside of the hub with the 4 screws marked](../media/pod4/annotated/B2-underside-screws-annotated-crop.jpg)

**You should see** the green control board (Control Board REV-11). Two blocks of small pads sit at its right edge, beside the compute module.

![The control board with the serial header J7 marked](../media/pod4/annotated/B8-board-top-annotated-crop.jpg)

**Undo:** put the grille back (tabs first, then slide it up), then the side panels, then lower the hub onto the bottom panel and refit the screws and feet.

## 2. Set the FTDI to 3.3 V and measure it

Do this before anything touches the hub.

1. Set the FTDI's voltage jumper to **3.3 V**.
2. Plug the FTDI into the Mac. Nothing is connected to the hub yet.
3. Set the multimeter to DC volts. Put the black probe on the FTDI's **GND** and the red probe on **VCC**.

**You should see** 3.2 to 3.4 V. If it reads about 5 V, stop and fix the jumper.

**Undo:** unplug the FTDI.

## 3. Find the serial pads

The serial console is header **J7**: the lower of the two pad blocks at the right edge of the board, a 2×7 Tag-Connect footprint. J10, just above it, is not the console. The GND/WP/SDA/SCL/3.3V header at the top left is an I2C EEPROM header, not serial.

| Pin | Signal | Where (J7 label at the top) |
|---|---|---|
| 1 | GND | Top row, rightmost pad |
| 6 | RX (into the board) | Bottom row, 3rd pad from the right |
| 8 | TX (out of the board) | Bottom row, 4th pad from the right |

Odd pins run along the top row, even pins along the bottom. The console runs at 3.3 V and **921600 baud**.

![J7 close-up with pins 1, 6 and 8 numbered](../media/pod4/annotated/D2-j10-j7-footprints-annotated-crop.jpg)

To double-check GND, set the multimeter to continuity, hold one probe on a metal shield or a screw pad and touch pin 1. It should beep.

Nothing to undo.

## 4. Solder the wires

1. Solder a wire to each of **GND, TX and RX** (pins 1, 8 and 6), or seat the Tag-Connect cable on J7.
2. Connect them to the FTDI, crossing TX and RX:

   | Hub | FTDI |
   |---|---|
   | GND (pin 1) | GND |
   | TX (pin 8) | RX |
   | RX (pin 6) | TX |

   Leave the FTDI's VCC pin unconnected.
3. With the multimeter, check continuity from each pad to its FTDI pin, and **no** continuity between neighbouring pads.

**Undo:** desolder the wires. Nothing else on the board has changed.

## 5. Install a serial terminal that can do 921600

> [!WARNING]
> On macOS, `screen` and `stty` can't set 921600 baud. They quietly stay at a lower rate, so U-Boot reads as garbage and you can't catch the autoboot prompt. Use pyserial's `miniterm`, which sets the real rate.

```sh
python3 -m pip install --user pyserial
```

Nothing to undo.

## 6. Open the serial console

1. Plug the FTDI into the Mac. The hub stays **unpowered**.
2. Find the device:

   ```sh
   ls /dev/tty.usbserial-*
   ```

   You should see something like `/dev/tty.usbserial-B0010NHK`. If nothing shows up, try another cable or port.
3. Open the console:

   ```sh
   python3 -m serial.tools.miniterm /dev/tty.usbserial-B0010NHK 921600
   ```

**You should see** a waiting, blank terminal. Nothing prints until the hub has power.

**Undo:** quit miniterm with `Ctrl-]`.

## 7. Interrupt U-Boot

1. Get ready to press a key (space or `Ctrl-C`) over and over.
2. Plug power into the hub.
3. When **`Hit any key to stop autoboot`** appears, keep pressing the key.

**You should see** a U-Boot prompt such as `=>`.

Early boot messages print at a lower baud, so the first few lines may be garbage. That's normal. If **everything** is garbage, check that miniterm is at 921600 and that TX and RX aren't swapped.

If it boots straight to Linux every time, try holding the key down before you plug in power. If it still never stops, don't force anything. This firmware may have the interrupt disabled, and this method won't work.

**Undo:** type `reset`, or unplug power.

## 8. Check the boot slot

```sh
printenv current_slot
```

**You should see** `current_slot=a`. The Pod 4 has an A/B layout, and `rootfs_a` is `mmcblk0p5`.

If it shows `b` or nothing, **stop**. Reset the firmware (step 15) and start again from step 7. Otherwise your password lands on a partition the hub doesn't boot.

Nothing to undo: this only reads.

## 9. Boot into a root shell

```sh
setenv bootargs "root=PARTLABEL=rootfs_a rootwait init=/bin/bash"
run bootcmd
```

**You should see** the kernel boot and stop at a root prompt (`#` or `bash#`) without asking for a login.

> [!NOTE]
> This changes the boot arguments for this one boot only. They aren't saved, so the next reboot is a normal Eight Sleep boot.

**Undo:** `reboot -f`.

## 10. Make the filesystem writable

```sh
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev
mount -t tmpfs tmpfs /run
mount -o remount,rw /
```

Each command should return silently. If `devtmpfs` says it's already mounted, that's fine.

> [!CAUTION]
> The root filesystem is writable until you reboot. Run only the commands in step 11.

**Undo:** `mount -o remount,ro /`, or reboot.

## 11. Set the passwords

Characters sent to the board at 921600 baud sometimes arrive corrupted, so don't type the password on the hub. Make a hash on the Mac and set it on the hub, then check that it arrived intact.

1. On the **Mac**, make a hash and copy it:

   ```sh
   openssl passwd -6
   ```

2. On the **hub**, set it for both users. Keep the single quotes, because the hash contains `$` signs:

   ```sh
   usermod -p '<hash>' root
   usermod -p '<hash>' rewt
   ```

   If characters go missing, paste in small pieces.
3. Read it back and compare it with the hash on the Mac, character by character:

   ```sh
   grep -E '^(root|rewt):' /etc/shadow
   ```

4. Write it to disk and reboot:

   ```sh
   sync
   reboot -f
   ```

Don't interrupt U-Boot this time. **You should see** a normal boot ending at a login prompt.

**Undo:** repeat steps 7 to 11 with a new password.

## 12. Block firmware updates

Log in on the serial console as `root` with your new password. Then disable and mask the update services:

```sh
systemctl disable --now swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
systemctl mask swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
```

**You should see** `Removed ...` and `Created symlink ... → /dev/null` lines. "Unit not found" for some names is fine.

> [!NOTE]
> free-sleep also masks `dac`, `frankenfirmware`, `telegraf` and `vector` at this point. Bedussi doesn't: the stock software keeps running until you switch to Bedussi with `tools/hub/takeover.sh`.

**Undo:**

```sh
systemctl unmask swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
systemctl enable --now swupdate swupdate.socket
```

This turns firmware updates back on, so only do it when going back to stock.

## 13. Get the hub on Wi-Fi

If the hub was already set up in the Eight Sleep app, it's probably on your Wi-Fi already. In that case, skip to finding its address.

To join a network, replace `NAME` (twice) and `PASSWORD`:

```sh
nmcli connection add type wifi con-name NAME ifname wlan0 ssid NAME \
  wifi-sec.key-mgmt wpa-psk wifi-sec.psk "PASSWORD" ipv4.method auto ipv6.method auto
nmcli connection reload
```

Find the hub's address:

```sh
nmcli -g ip4.address device show wlan0
```

**You should see** something like `192.168.1.50/24`. The part before `/24` is `<hub>` in the rest of the docs.

**Undo:** `nmcli connection delete NAME`.

## 14. Turn on SSH

The stock system already runs sshd on **port 8822** through `sshd.socket`, which is on by default and survives reboots. You only need to give it a config and your key.

> [!WARNING]
> Don't add your own `sshd.service`. It fights `sshd.socket` for port 8822 and fails with "Address in use".

1. On the **Mac**, make a key if you don't have one, and copy the public half:

   ```sh
   ssh-keygen -t ed25519 -f ~/.ssh/bedussi_pod -C bedussi-pod
   cat ~/.ssh/bedussi_pod.pub
   ```

2. On the **hub**, write the SSH config:

   ```sh
   cat > /etc/ssh/sshd_config <<'EOF'
   Port 8822
   AuthorizedKeysFile /home/root/ssh/authorized_keys
   PubkeyAuthentication yes
   PasswordAuthentication no
   PermitRootLogin yes
   AllowUsers root rewt
   UsePAM yes
   EOF
   chmod 600 /etc/ssh/sshd_config
   ```

3. Add your public key, replacing the example line with the one you copied:

   ```sh
   mkdir -p /home/root/ssh
   echo 'ssh-ed25519 AAAA... bedussi-pod' > /home/root/ssh/authorized_keys
   chmod 644 /home/root/ssh/authorized_keys
   sync
   reboot
   ```

4. From the **Mac**, once the hub is back up:

   ```sh
   ssh -i ~/.ssh/bedussi_pod -p 8822 root@<hub> id
   ```

**You should see** `uid=0(root)` with no password prompt.

Keep the serial console connected until this works, because password login over SSH is off. Once it does, unplug the FTDI and close the hub (step 1 in reverse). Everything else happens over SSH.

**Undo:** `rm /etc/ssh/sshd_config /home/root/ssh/authorized_keys`, then reboot.

## 15. Go back to stock

Do these in order:

1. **Turn firmware updates back on** (undoes step 12):

   ```sh
   systemctl unmask swupdate swupdate.socket swupdate-progress defibrillator eight-kernel
   systemctl enable --now swupdate swupdate.socket
   ```

2. **Reset the firmware.** Follow free-sleep's `docs/pod_4_teardown/3_reset_firmware.png`. This restores the stock firmware and wipes the password and SSH changes.
3. **Set the Pod up again** in the Eight Sleep app: remove it from your account and add it back as a new Pod.
4. **Put the hub back together** (step 1 in reverse) and plug it into the cover.

The soldered wires do nothing when nothing is connected to them. You can leave them in place or desolder them.

## Next

With SSH working, take a first look at the hub from the Mac:

```sh
tools/capture/inventory.sh <hub>
```

Then follow the [hub API](../API.md) to install Bedussi and pair the app.
