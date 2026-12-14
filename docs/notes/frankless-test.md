# Pod 4 direct UART test, 2026-12-13

Thermal control passed. The first sensor ping timed out.
Local evidence lives under `captures/2026-12-13/frankless/`.
Times below start at the first thermal ping in `trace.txt`.

| Seconds | Observation |
|---:|---|
| 0.006 | Thermal firmware replied `81 00 46`. The test skipped the bootloader. |
| 0.022 | The board logged `command set_side left enabled (3000)`. |
| 9 to 59 | Six pump reports showed 1,912 to 1,916 rpm left and 0 right. |
| 31.193 | Sensor traffic stopped after 624 piezo, 624 presence, 63 `33` and two log frames. Piezo headers showed 500 Hz and gains of 400 each. |
| 60.037, 60.047 | Both off echoes matched the saved 34.20 °C targets. The left pump logged 0% power. |
| 60.047 | The test sent its first sensor request, `7e 01 01 dc bd`. |
| 61.047 | The reply deadline expired. The test repeated both off commands and exited. |

Capybara logged `PendingDisconnect` at 02:42:53 UTC on December 14.
It started a disconnect timer at 02:43:03. It later logged a missing heartbeat and skipped the status update.
The journal shows no Capybara reset or restart during the test.
An earlier sensor poll needs a separate supervised test.

Systemd stopped frank at 02:42:22 UTC and started it at 02:43:24.
The hub logged `frank connected` that second. Frank found the sensor bootloader at 02:44:04 and resumed sampling at 02:44:08.
Capybara logged `sensor reconnected` at 02:44:33.
Fresh API readings matched the baseline. Both sides were off at level 40 and the light was at 100.
The tracer reattached with the original six ports.

## Build and safeguards

From the repository root on the Mac, build the Linux example with the musl target installed.

```sh
cargo build -j 2 --locked --release --target aarch64-unknown-linux-musl -p stm32-proto --example frankless
```

The example requires `--supervised`. The caller manages frank and the tracer.
The test used a temporary systemd mask, a 110 s timeout and a separate 150 s recovery timer.
The hub stored the binary and both output streams in RAM under `/tmp/frankless/`.
Standard output records timestamped wire bytes. Standard error records thermal logs and failures.
The encoder rejects outgoing frames that need escapes. Host stuffing still needs an echo test.
