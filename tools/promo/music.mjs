// Stretches a library music track to the length of the video without a new
// paid generation: plays it up to a point, jumps back a whole number of bars
// where the waveform matches best, and plays on to its own ending.
//
//   node tools/promo/music.mjs <track.mp3> <bpm> <min seconds>  ->  run/promo/music.wav + music.json
import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const FF = process.env.FF || 'D:/projects/_claude/claude-bear-promo-video/.work/tools/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe';
const [track, bpm, minLen] = [process.argv[2], Number(process.argv[3]), Number(process.argv[4])];
const SR = 8000;
const raw = execFileSync(FF, ['-v', 'error', '-i', track, '-ac', '1', '-ar', String(SR), '-f', 'f32le', '-'], { maxBuffer: 1 << 28 });
const x = new Float32Array(raw.buffer, raw.byteOffset, raw.length / 4);
const len = x.length / SR;
const bar = (4 * 60) / bpm;
const k = Math.ceil((minLen - len) / bar);
// 1) Coarse: onset envelopes (10 ms frames) over 3 s, so the rhythm and the
//    section match, not just one waveform cycle.
const HOP = SR / 100;
const env = [];
for (let i = 0; i + 2 * HOP < x.length; i += HOP) { let s = 0; for (let j = 0; j < 2 * HOP; j++) s += x[i + j] * x[i + j]; env.push(Math.sqrt(s / (2 * HOP))); }
const on = env.map((v, i) => Math.max(0, v - (env[i - 1] || 0)));
const corr = (f, a, b, n) => { let ab = 0, aa = 0, bb = 0; for (let i = 0; i < n; i++) { const u = f[a + i], v = f[b + i]; ab += u * v; aa += u * u; bb += v * v; } return ab / Math.sqrt(aa * bb + 1e-12); };
let coarse = { score: -1 };
for (let J = Math.round((k * bar - 0.3) * 100); J <= Math.round((k * bar + 0.3) * 100); J++) {
  for (let t1 = Math.max(1200, J + 200); t1 <= Math.min(3600, len * 100 - 600); t1 += 2) {
    const s = corr(on, t1 - 150, t1 - 150 - J, 300) + corr(env, t1 - 150, t1 - 150 - J, 300);
    if (s > coarse.score) coarse = { score: s, J: J / 100, t1: t1 / 100 };
  }
}
// 2) Fine: waveform match within 15 ms around the coarse jump.
const W = Math.round(0.4 * SR);
let best = { score: -1 };
for (let j = Math.round((coarse.J - 0.015) * SR); j <= Math.round((coarse.J + 0.015) * SR); j++) {
  const a = Math.round(coarse.t1 * SR), b = a - j;
  const score = corr(x, a - W / 2, b - W / 2, W);
  if (score > best.score) best = { score, J: j / SR, t1: coarse.t1, coarse: coarse.score / 2 };
}
const out = root + 'run/promo/music.wav';
// First part [0, t1], then [t1 - J, end] with a 120 ms crossfade at the join.
const t1 = best.t1, t2 = t1 - best.J;
execFileSync(FF, ['-v', 'error', '-y', '-i', track, '-i', track, '-filter_complex',
  `[0:a]atrim=0:${(t1 + 0.06).toFixed(4)},asetpts=PTS-STARTPTS[a];[1:a]atrim=${(t2 - 0.06).toFixed(4)},asetpts=PTS-STARTPTS[b];[a][b]acrossfade=d=0.12:c1=tri:c2=tri[m]`,
  '-map', '[m]', '-ar', '48000', '-ac', '2', out]);
const total = len + best.J;
writeFileSync(root + 'run/promo/music.json', JSON.stringify({ track, bpm, bars: k, jump: best.J, at: t1, score: best.score, length: total }, null, 1));
console.log(`track ${len.toFixed(2)} s, jump back ${best.J.toFixed(3)} s (${k} bars) at ${t1.toFixed(2)} s, match ${best.score.toFixed(3)} (rhythm ${best.coarse.toFixed(3)}), result ${total.toFixed(2)} s`);
