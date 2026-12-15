// Mixes the sound of the tutorial and muxes it with the picture:
// voice pieces at their timeline places, the music ducked under the voice,
// small synthesized clicks, key taps and the scanner beep. Writes the final
// mp4 and Spanish subtitles (.srt) into out/promo/.
//
//   node tools/promo/audio.mjs
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const promo = root + 'run/promo/';
const out = root + 'out/promo/';
mkdirSync(out, { recursive: true });
const FF = process.env.FF || 'D:/projects/_claude/claude-bear-promo-video/.work/tools/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe';
const tl = JSON.parse(readFileSync(promo + 'timeline.json', 'utf8'));
const music = JSON.parse(readFileSync(promo + 'music.json', 'utf8'));
const total = Number(process.env.TOTAL || music.length);
const ff = (args) => execFileSync(FF, ['-v', 'error', '-y', ...args], { stdio: ['ignore', 'inherit', 'inherit'] });

// Small sounds, made here (no paid generation).
ff(['-f', 'lavfi', '-i', 'anoisesrc=d=0.025:c=pink:a=0.9', '-af', 'highpass=f=1800,afade=t=out:st=0.004:d=0.021,volume=0.5', '-ar', '48000', '-ac', '2', promo + 'sfx-click.wav']);
ff(['-f', 'lavfi', '-i', 'anoisesrc=d=0.014:c=white:a=0.6', '-af', 'highpass=f=3500,afade=t=out:st=0.002:d=0.012,volume=0.18', '-ar', '48000', '-ac', '2', promo + 'sfx-key.wav']);
ff(['-f', 'lavfi', '-i', 'sine=f=2700:d=0.11', '-af', 'afade=t=in:d=0.005,afade=t=out:st=0.09:d=0.02,volume=0.22', '-ar', '48000', '-ac', '2', promo + 'sfx-beep.wav']);

const inputs = ['-i', promo + 'music.wav'];
const voiceFiles = [...new Set(tl.voiceSegments.map((s) => s.file))];
for (const f of voiceFiles) inputs.push('-i', promo + f);
const sfxTypes = ['click', 'key', 'beep'];
for (const s of sfxTypes) inputs.push('-i', promo + `sfx-${s}.wav`);
const idx = (f) => 1 + voiceFiles.indexOf(f);
const sidx = (s) => 1 + voiceFiles.length + sfxTypes.indexOf(s);

const parts = [];
// Voice.
const vSegs = tl.voiceSegments;
const perFile = {};
vSegs.forEach((s) => { (perFile[s.file] = perFile[s.file] || []).push(s); });
const vLabels = [];
for (const [f, segs] of Object.entries(perFile)) {
  const names = segs.map((_, i) => `v${idx(f)}_${i}`);
  parts.push(`[${idx(f)}:a]aresample=48000,aformat=channel_layouts=stereo,asplit=${segs.length}${names.map((n) => `[${n}s]`).join('')}`);
  segs.forEach((s, i) => {
    const ms = Math.round(s.at * 1000);
    parts.push(`[${names[i]}s]atrim=${s.a.toFixed(3)}:${s.b.toFixed(3)},asetpts=PTS-STARTPTS,afade=t=in:d=0.01,afade=t=out:st=${Math.max(0, s.b - s.a - 0.02).toFixed(3)}:d=0.02,adelay=${ms}|${ms}[${names[i]}]`);
    vLabels.push(`[${names[i]}]`);
  });
}
parts.push(`${vLabels.join('')}amix=inputs=${vLabels.length}:normalize=0,apad=whole_dur=${total.toFixed(3)},volume=1.15[voice]`);
parts.push(`[voice]asplit=2[vmix][vsc]`);
// Effects.
const sLabels = [];
for (const type of sfxTypes) {
  const evs = tl.sfx.filter((e) => e.type === type);
  if (!evs.length) continue;
  parts.push(`[${sidx(type)}:a]asplit=${evs.length}${evs.map((_, i) => `[${type}${i}s]`).join('')}`);
  evs.forEach((e, i) => { const ms = Math.round(e.t * 1000); parts.push(`[${type}${i}s]adelay=${ms}|${ms}[${type}${i}]`); sLabels.push(`[${type}${i}]`); });
}
parts.push(`${sLabels.join('')}amix=inputs=${sLabels.length}:normalize=0[sfx]`);
// Music under the voice.
parts.push(`[0:a]volume=0.32,afade=t=in:d=0.25,afade=t=out:st=${(total - 0.8).toFixed(3)}:d=0.8[m]`);
parts.push(`[m][vsc]sidechaincompress=threshold=0.03:ratio=8:attack=20:release=400:makeup=1[md]`);
parts.push(`[vmix][md][sfx]amix=inputs=3:normalize=0:duration=first,alimiter=limit=0.85,loudnorm=I=-14:TP=-2.5:LRA=11,aresample=48000[mix]`);

ff([...inputs, '-filter_complex', parts.join(';'), '-map', '[mix]', '-t', total.toFixed(3), '-c:a', 'pcm_s16le', promo + 'mix.wav']);
const final = out + (process.env.OUT || 'almacen-tutorial-es') + '.mp4';
ff(['-i', promo + 'picture.mp4', '-i', promo + 'mix.wav', '-map', '0:v', '-map', '1:a', '-c:v', 'copy', '-c:a', 'aac', '-b:a', '192k', '-t', total.toFixed(3), '-movflags', '+faststart', final]);

// Subtitles.
const ts = (t) => { const ms = Math.round(t * 1000); const h = Math.floor(ms / 3600000), m = Math.floor(ms / 60000) % 60, s = Math.floor(ms / 1000) % 60; return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')},${String(ms % 1000).padStart(3, '0')}`; };
writeFileSync(out + (process.env.OUT || 'almacen-tutorial-es') + '.srt', tl.subs.map((s, i) => `${i + 1}\n${ts(s.t0)} --> ${ts(s.t1)}\n${s.text}\n`).join('\n'));
console.log('written', final);
