# Photo and screenshot checklist

What to photograph or capture at each step, so the project can later become a detailed, shareable guide. It follows [the root runbook](runbooks/root-pod4.md) and [PHASE-1.md](PHASE-1.md) in order. Tick items off as you go.

Several shots also answer open questions (marked **Answers:**). Take those even if you skip the rest.

## How to shoot

- **Before you touch anything, photograph it.** Then shoot after each change from the same angle.
- **Board shots:** good even light, no flash glare, phone macro mode, straight on. Put a ruler or coin in one shot of each area for scale.
- **Chip markings:** fill the frame. Tilt the light until the laser-etched text is readable. Check it on the computer before you close the hub.
- **Terminal output:** save the text as well as screenshots. Text can be searched, quoted and redacted. Use `screen -L` for the serial console, and keep the files the capture scripts write.
- **App screens:** take screenshots on the phone right after each action. Their timestamps line up with `actions.log`.

## Where to keep them

- **Originals:** `captures/media/<section>/<ID>-<short-name>.jpg`, for example `captures/media/B/B9-emmc-chip.jpg`. `captures/` is git-ignored, so originals never get committed by accident.
- **Copies for the guide:** go in the repo only after they've been redacted (see [Privacy](#privacy-before-sharing)).

## A. Before you start

- [ ] **A1** All tools laid out together: FTDI adapter, jumper wires, multimeter, Torx bits, soldering iron or Tag-Connect cable.
- [ ] **A2** The FTDI's voltage jumper, close up, set to 3.3 V.
- [ ] **A3** Hub in place with every cable connected: power, water lines, cover cable. You'll need this to put it back.
- [ ] **A4** The label on the hub's underside: model, FCC ID, serial. **Answers:** exact hardware revision. Redact the serial for sharing.
- [ ] **A5** App screenshots of the Pod's device and firmware pages: the "before" state.
- [ ] **A6** App screenshots showing the bed working normally: a side on, a temperature change. Proves the starting point.

## B. Opening the hub (runbook step 1)

- [ ] **B1** Underside with the rubber feet still on.
- [x] **B2** Feet peeled back, showing the 4 screws.

  ![Hub underside with the four T20 screws marked](media/pod4/annotated/B2-underside-screws-annotated-crop.jpg)

- [ ] **B3** The bit seated in a screw, with the bit's size marking visible. **Answers:** the bit size (T20, confirmed 2026-12-09).
- [ ] **B4** Lifting the hub off the bottom panel.
- [ ] **B5** A side panel half slid off, showing which way it slides.
- [ ] **B6** The front grille's top and bottom tabs, close up. The runbook calls them fiddly to reseat.
- [ ] **B7** The opened hub, whole, from the front.
- [x] **B8** The whole board, straight on and high resolution: the base image for annotated diagrams. Shoot both sides if the back is reachable without unscrewing the board.

  ![Control board, top side, annotated](media/pod4/annotated/B8-board-top-annotated-crop.jpg)

- [ ] **B9** Close-up of each chip's markings, one photo per chip:
  - [ ] The processor or SoM (Variscite module?). **Answers:** is it an i.MX8M Mini?
  - [ ] The flash chip. **Answers:** 8 GB or 32 GB, and which maker.
  - [ ] The Wi-Fi / Bluetooth module.
  - [ ] Both STM32 microcontrollers.
  - [ ] Any other radio module or antenna. **Answers:** how the hub talks to the Base and speaker (open question 3).
  - [ ] RAM, and any unknown chips.
- [ ] **B10** Board text: "CONTROL BOARD REV-11", the model number, revision codes.
- [ ] **B11** Every connector, with what plugs into it.

## C. FTDI at 3.3 V (step 2)

- [ ] **C1** Multimeter probes on the FTDI's GND and VCC, with the display reading about 3.3 V in the same shot.

## D. Debug pads and pinout (steps 3–4)

- [x] **D1** The debug pad cluster, macro, with scale. **Answers:** pinout on a Pod 4 (open question 1).
- [x] **D2** The pad cluster with a little context around it, so people can find it on the board.

  ![J10 and J7 footprints on the board](media/pod4/annotated/D2-j10-j7-footprints-annotated-crop.jpg)

- [ ] **D3** The continuity probe on the GND pad, with the meter visible.
- [ ] **D4** If you probe TX while it boots: the meter on the TX pad reading about 3.3 V.
- [x] **D5** Your filled-in pinout ("GND = pad _, TX = pad _, RX = pad _"), as a photo of the note or a sketch. It becomes the guide's pinout diagram.

## E. Wiring (step 5)

- [ ] **E1** Each solder joint, macro: three photos, showing no bridges between pads.
- [ ] **E2** The wires running from the pads to the FTDI, with wire colours and FTDI pin labels readable (TX↔RX crossed, VCC left free).
- [ ] **E3** How the wires are routed and strain-relieved.
- [ ] **E4** If used instead: the Tag-Connect cable seated on the header.

## F. Serial console and root (steps 6–11)

Save the text logs; screenshot the key moments.

- [ ] **F1** Mac terminal listing `/dev/tty.usbserial*`.
- [ ] **F2** The `screen` command running at 921600 baud.
- [ ] **F3** The full boot log as text, plus a screenshot of the first lines.
- [ ] **F4** The U-Boot prompt after interrupting it. **Answers:** can U-Boot be interrupted (open question 2)? Answered: yes.
- [ ] **F5** `printenv` showing `current_slot`. **Answers:** is there an A/B root partition? Answered: yes, `current_slot=a`.
- [ ] **F6** The kernel booting to the root shell prompt.
- [ ] **F7** The remount commands returning cleanly.
- [ ] **F8** `passwd` reporting success. Make sure no password is visible.

## G. Firmware block, Wi-Fi and SSH (steps 12–14)

- [ ] **G1** The `systemctl mask` output for the update units.
- [ ] **G2** `ip addr` showing the hub's address. Redact the IP and MAC for sharing.
- [ ] **G3** `systemctl status sshd` showing active (running).
- [ ] **G4** The first `ssh -p 8822` login from the Mac with no password prompt.

## H. Putting it back together

- [ ] **H1** How the serial wires leave the case, if you keep them attached.
- [ ] **H2** The closed hub back in place, with cables matching A3.
- [ ] **H3** App screenshot of the bed still working after root: a side on, a temperature change.

## I. Stage 1: inventory

- [ ] **I1** Terminal at the start and end of `tools/capture/inventory.sh`. The useful content is `inventory.txt` itself; keep it, no screenshots needed.

## J. Stage 2: captures

For each scripted action, screenshot the app at the moment you press Enter. Where something physical happens, photograph that too. These become the guide's "what we recorded" pictures.

- [ ] **J1** `dac.sock` capture (`capture-frank.sh`). App screenshots of:
  - [ ] Each side turned on and off.
  - [ ] Temperature up and down.
  - [ ] Priming.
  - [ ] Setting an alarm, the alarm firing, snooze, and stop.
  - [ ] Any setting changed (LED brightness, gain).
- [ ] **J2** Base (`capture-base.sh`). A photo of the bed and an app screenshot for each of: head up, feet up, flat, and each preset. Shoot every bed photo from the same spot.
- [ ] **J3** Speaker (`capture-speaker.sh`). App screenshots of the volume steps, each soundscape, and the sleep timer. A short video for the sound itself, if it's useful.
- [ ] **J4** Cloud traffic (`capture-cloud.sh`). Just a screenshot of the run. The output is the record.

## K. Overnight raw sensor recording (bedussi-observe)

- [ ] **K1** `journalctl -u bedussi-observe` showing "found RAW files" and/or "connected to NATS". **Answers:** which source the hub uses (open question 6).
- [ ] **K2** `df -h /persistent` before and after a night. **Answers:** free space and size per night (open question 8).
- [ ] **K3** The morning `bedussi-observe summary` output.
- [ ] **K4** **For every recorded night,** screenshots of Eight Sleep's own sleep report: sleep stages, heart rate, HRV and breathing rate. That's the ground truth our metrics will be compared against later. Keep them private (see below).

## L. Back to stock (step 15), if done

- [ ] **L1** The pads after desoldering, clean and with no bridges.
- [ ] **L2** App screenshot of the bed working on stock.

## M. Later phases

Capture these as they're built: installing Bedussi on the hub, the first boot of Bedussi running the bed, every iOS app screen, the admin web page, Home Assistant entities, and a bed photo for each feature demo.

## Privacy before sharing

The originals stay private. Before a copy goes in the guide:

- [ ] Blur serial numbers, FCC-label serials, device labels and `sensorLabel` values.
- [ ] Blur MAC addresses, IP addresses, Wi-Fi network names, hostnames and the Eight Sleep account email.
- [ ] Remove the photo's location and other metadata: export from Preview, or `exiftool -all= file.jpg`.
- [ ] Check the background for anything personal: room, mail, screens.
- [ ] Never share sleep reports or biometric screenshots (K4, J1 alarm times) unless you're happy for them to be public.
