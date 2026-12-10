# Endel soundscapes (experimental)

The hub can play Endel's **Sleep** and **Rainy Outside** soundscapes on the Base speaker. Off by default: turn it on in the app under **Settings → Experimental → Endel soundscapes** (`setEndel`, [API.md](API.md)). "Endel Sleep" and "Endel Rainy Outside" then show with the other sounds and works with the sleep timer.

> [!WARNING]
> This is not an Endel API. It uses the route Endel's own web player at app.endel.io uses, found by watching that page. Endel can change or close it at any time, and using it outside Endel's apps may be against Endel's terms. Sleep is free in Endel's apps. Rainy Outside (`sleep_rain`) is a premium bank for Endel subscribers: Endel's server doesn't check, but playing it without a subscription goes around their paywall.

## How it plays

1. On `playSound`, the hub asks `https://app.endel.io/api/pacific?mode=<bank>&hour=<local hour>&hlsjs=1&duration=<minutes>` for an HLS playlist. `hour` is the bed's local hour (the time zone the app sets), since Endel shapes the sound to the time of day. `duration` is the sleep timer plus a minute, or 24 hours without a timer.
2. The playlist lists 60 s ADTS AAC files (32 kHz stereo) on `endelcdn.net`. The hub refuses any entry not on that host.
3. The Pod's ffmpeg has no TLS, so the hub downloads the files itself with the Pod's curl, up to 3 ahead of the one playing, into `<dir>/endel-spool/<start ms>/` (about 1 MB each). It writes them in order into ffmpeg's stdin (`-f aac -i pipe:0`) and deletes each once written. ffmpeg resamples to 44.1 kHz, fades in and out as for any soundscape, and pipes PCM into `pacat` as usual ([PROTOCOLS.md](PROTOCOLS.md) §4). The spool goes when playback ends, and at hub start.
4. Endel's mean level is about −19 dB, the same as the built-in sounds (−20 dB), so one volume suits all.

Needs the internet to start. If Endel can't be reached, `playSound` returns 502. Once playing, the files ahead cover a Wi-Fi drop of about 3 minutes: each file is retried every few seconds, with a fresh curl each time, for up to 150 s before it is skipped (a minute of sound missing), and the next one is tried. After a hub restart the hub fetches a new playlist. An alarm never uses it: a wake-up shouldn't depend on the internet.

On 2026-12-10, Rainy Outside played 4 minutes with Endel's CDN blocked on the hub for 100 s in the middle: playback ran on from the files ahead. Checked on 2026-12-09: the Pod's curl fetches the playlist over HTTPS, and the curl → ffmpeg pipeline makes 90 s of audio across a file boundary on the Mac. On 2026-12-10 Endel Sleep played 2 minutes on the Base speaker, through a hub restart, and stopped on time.
