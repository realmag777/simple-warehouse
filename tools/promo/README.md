# Tutorial video (Spanish)

A step-by-step guide for the gym staff, about 3 min 15 s, in 11 chapters:
new supplier, new product, receiving with and without the scanner, selling
with and without it, documents, a stock adjustment, a customer return, an
order to a supplier, a stock count. Every picture is a real screen of the
program; the cursor, zoom, highlights and subtitles are drawn on top,
synchronised with the voice word by word. The first 1-minute cut (supplier,
receive, sell) is at git tag `promo-es-v1`.

`capture.mjs` defines the film: the scene list, the title and end cards and
every beat with the word it is anchored to. `timeline.mjs` adds a short pause
to the voice wherever the picture needs more time than the sentence gives.

## Pipeline

| Step | Script | Output (git-ignored) |
|---|---|---|
| Throw-away demo copy on port 8792 | see below | `run/promo-stand/` |
| Voice, one file per scene | `voice.es.json` + an ElevenLabs text-to-speech script with character timings (not in this repository) | `run/promo/voice/*.mp3` + character timings |
| Real screens, one still per step and per typed character | `capture.mjs` | `run/promo/stills/`, `run/promo/beats.json` |
| Timeline: each click on the word that names it | `timeline.mjs` | `run/promo/timeline.json` |
| Music stretched to the length by jumping back whole bars | `music.mjs <track> <bpm> <min s>` | `run/promo/music.wav` |
| Picture, frame by frame in headless Edge | `render.mjs` (`--at t1,t2` for single frames) | `run/promo/picture.mp4` |
| Sound mix and final file | `audio.mjs` (`OUT=<name>`) | `out/promo/<name>.mp4` + `.srt` |

Order: stand, voice, `capture.mjs`, `timeline.mjs`, `music.mjs`, then
`TOTAL=<music end> node tools/promo/render.mjs`, then
`TOTAL=<music end> OUT=almacen-guia-es node tools/promo/audio.mjs`.
`TOTAL` is where the music has faded out (`silencedetect` at -45 dB), so the
final chord sounds over the end card.

The intro voice `s0x_intro` is spliced from two takes: the first sentence of
`s1_intro` (the program's name was clearer there) and the rest of `s0_intro`.

Music of the full guide: a new ElevenLabs Music track made for it (196 s,
same prompt style as the 1-minute cut), kept with its prompt in a music
library outside the repository; its lead-in silence trimmed and one bar
repeated by `music.mjs`.

The demo copy is separate from the development stand:

```powershell
$st = "run\promo-stand"; New-Item -ItemType Directory -Force $st | Out-Null
Copy-Item target\debug\almacen.exe "$st\almacen.exe"
Set-Content "$st\settings.json" -Encoding ascii -Value '{ "port": 8792, "autostart": false, "open_browser_on_start": false }'
Start-Process "$st\almacen.exe" -ArgumentList "--seed-demo","120" -WorkingDirectory $st -WindowStyle Hidden -Wait
Start-Process "$st\almacen.exe" -ArgumentList "--demo","--no-browser" -WorkingDirectory $st -WindowStyle Hidden
```

`capture.mjs` writes into that demo (a supplier, a receipt, a sale): seed it
again before a second capture.

## Choices

- Look: the program in a rounded window over a dark blue gradient; the
  number and name of the step above it, subtitles below. Camera pushes in to
  where the work happens (forms, scanner field) and pulls back to the whole
  screen when a top button is pressed, so the viewer sees where it is.
- Voice: ElevenLabs `eleven_multilingual_v2`, voice "Lucas" (es-ES).
  Pauses are added after a few words (`HOLDS` in `timeline.mjs`) so that the
  typing on screen finishes before the next sentence; the voice is never sped up.
- Sounds: clicks, key taps and the scanner beep are synthesized by ffmpeg.
- Data shown is the seeded demo: fictional suppliers and an `example.com` address.
