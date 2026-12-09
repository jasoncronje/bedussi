# Stage 2 — Speaker, 2026-12-08

Method: on the hub, `btmon -w` (HCI btsnoop) + `pactl subscribe`/`pactl list`
while driving the app. Read-only. Traces pulled (`*.btsnoop.gz`, `*.pactl.txt`).

## The speaker IS the Base, over Bluetooth A2DP
- PulseAudio sink: `bluez_sink.YY_YY_YY_YY_YY_YY.a2dp_sink` — `YY:YY:YY:YY:YY:YY`
  is the Base ("B12"). So soundscapes/alarm audio play Pod → A2DP → Base speaker.
  There is no separate speaker device.
- Sink format: `s16le 2ch 44100Hz`. Idle = SUSPENDED, playing = RUNNING.

## Playback path
- `Eight.Capybara` (pid 449) is the audio player — its PulseAudio client is named
  **"Eight Player"**. On play it creates a **sink-input** feeding PCM to the bluez
  sink; PulseAudio does the A2DP/SBC encoding to the Base.
- Audio source is an **in-memory `memfd:pulseaudio` (deleted)** held by Capybara —
  not a sound file on disk (none found under /opt/eight, /persistent, /usr/share).
  So soundscapes are generated/decoded in-memory by Capybara, not played from a
  local file path.

## Control mapping — confirmed
- **Volume = the PulseAudio sink-input volume, linear, equal to the app %.**
  - app vol 40 → `40% / 26200` ; app vol 60 → `60% / 39300`. Direct 1:1.
- **Play** → sink SUSPENDED→RUNNING, new sink-input "Eight Player" appears.
- **Stop** → sink back to SUSPENDED.

## Captured actions (actions.log, Mac wall-clock)
- play "brown noise" @ vol 40
- volume → 60
- stop

## Implication for v1
Driving the speaker locally = play PCM into PulseAudio (or set the bluez sink
input) and set sink-input volume. No cloud needed for the audio itself; the app
command path (what tells Capybara to play) still comes app→cloud→Capybara.

## Not yet captured
- Which exact soundscapes exist / how Capybara gets them (cloud fetch vs bundled).
- Sleep timer behaviour. Alarm *sound* (vs the Base vibration — separate path).
- Alarm re-run (full-fd strace), raw sensors (NATS).
