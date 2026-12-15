# Tutorial video (Spanish, about 58 s)

A short tutorial for the gym staff: add a supplier, receive goods with the
scanner, sell at the counter. Every picture is a real screen of the program;
the cursor, zoom, highlights and subtitles are drawn on top, synchronised
with the voice word by word.

## Pipeline

| Step | Script | Output (git-ignored) |
|---|---|---|
| Throw-away demo copy on port 8792 | see below | `run/promo-stand/` |
| Voice, one file per scene | `voice.es.json` + `ai-video-toolkit/scripts/tts.mjs` | `run/promo/voice/*.mp3` + character timings |
| Real screens, one still per step and per typed character | `capture.mjs` | `run/promo/stills/`, `run/promo/beats.json` |
| Timeline: each click on the word that names it | `timeline.mjs` | `run/promo/timeline.json` |
| Music stretched to the length by jumping back whole bars | `music.mjs <track> <bpm> <min s>` | `run/promo/music.wav` |
| Picture, frame by frame in headless Edge | `render.mjs` (`--at t1,t2` for single frames) | `run/promo/picture.mp4` |
| Sound mix and final file | `audio.mjs` | `out/promo/almacen-tutorial-es.mp4` + `.srt` |

Order: stand, voice, `capture.mjs`, `timeline.mjs`, `music.mjs`, then
`TOTAL=<music length> node tools/promo/render.mjs`, then `audio.mjs`.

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
