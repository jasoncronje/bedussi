# Base — clean steps and a move from the hub, 2026-12-09

Bed in Bedussi control mode (dac stopped); Capybara still running.

## Recording 1: the Eight Sleep app (`base-app-20261209.btsnoop.gz`, not in git)
`btmon -w` on the hub, 06:13–06:20 PST. The owner tapped, in order: Flat, head
10, 20, 30, max, Flat, feet 10, 20, max (20), Flat. Head max on the app is
not known yet.

- The app talks to the **hub** over BLE (iPhone, ACL 0x202, encrypted ~96-byte
  writes to the hub's handle 0x001f). Capybara then writes plain 20-byte
  frames to the Base (ACL 0x200, handle 0x000a).
- Head targets: 10 → 277, 20 → 533, 30 → 920, max → 1608. Feet: 10 → 350,
  20 → 740 (and 700 on the last step).
- The Base reports position in `22` notifications: feet u16 at payload 1,
  head at 3, copies at 5 and 7.
- The last two bytes are a u16 LE sum (frames ending `…1205`), not a sum byte
  plus a `04` terminator.
- The final Flat is not in the recording; the feet were at 700 when it stopped.

## Recording 2: the hub moves the Base (`base-hub-move-20261209.btsnoop.gz`, not in git)
`busctl call org.bluez …/char0009 org.bluez.GattCharacteristic1 WriteValue`
with `23 0f 06`, `19 b0`, `21 32 05 0000`, `19 b0`, `21 32 06 1501`, then the
same back to 0. The Base reported head 277 and feet 0, then head 0. One keepalive
write failed with "In Progress" (it overlapped a write of Capybara's); the
moves went through.

Decoder: `python3 -I btatt.py <file.btsnoop>` prints every ATT write and
notification (btmon's monitor format: opcode 4 = ACL TX, 5 = ACL RX).
