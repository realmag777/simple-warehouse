// Builds the timeline of the tutorial video from the captured beats
// (run/promo/beats.json: scenes, titles, beats) and the voice files with
// their character timings (run/promo/voice/*.json): every click lands on the
// word that names it. Where the picture needs more time than the sentence
// gives (typing, a cursor travelling across the screen), a short pause is
// added to the voice before the next anchor word; the voice is never sped up.
//
//   node tools/promo/timeline.mjs   ->  run/promo/timeline.json
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const promo = root + 'run/promo/';
const film = JSON.parse(readFileSync(promo + 'beats.json', 'utf8'));
const UW = film.viewport.w, UH = film.viewport.h;

const TITLE = 1.5;      // title card before the first word
const GAP = 0.6;        // silence between scenes
const END_CARD = 2.6;   // end card after the last word (the music may make it longer)
// Extra pauses after a word, on top of the automatic ones: [word, occurrence, seconds].
const HOLDS = {
  s2_proveedor: [['correo', 1, 0.6]],
  s3_recibir: [['compra', 1, 0.3]],
};
// Minimum time a beat needs before the next one starts.
function need(b) {
  if (b.kind === 'type') return 0.4 + (b.after.length - 1) * 0.055;
  if (b.kind === 'show') return 1.0;
  if (b.kind === 'scan') return 0.75;
  if (b.kind === 'click') return 0.65;
  return 0;
}
const SMALL = new Set(['el', 'la', 'los', 'las', 'y', 'o', 'de', 'del', 'un', 'una', 'en', 'con', 'por', 'lo', 'te', 'a', 'al', 'que', 'su']);

function voice(sceneId) {
  const file = readdirSync(promo + 'voice').find((f) => f.startsWith(sceneId + '__') && f.endsWith('.json'));
  if (!file) throw new Error('no voice for ' + sceneId);
  const j = JSON.parse(readFileSync(promo + 'voice/' + file, 'utf8'));
  const a = j.alignment;
  const words = [];
  let cur = null;
  a.characters.forEach((c, i) => {
    if (/[\p{L}\p{N}]/u.test(c)) {
      if (!cur) cur = { w: '', s: a.character_start_times_seconds[i] };
      cur.w += c; cur.e = a.character_end_times_seconds[i];
    } else if (cur) { words.push(cur); cur = null; }
  });
  if (cur) words.push(cur);
  const tokens = j.text.split(/\s+/).filter((t) => /[\p{L}\p{N}]/u.test(t));
  if (tokens.length !== words.length) throw new Error(sceneId + ': tokens ' + tokens.length + ' vs words ' + words.length);
  words.forEach((w, i) => { w.token = tokens[i]; w.i = i; });
  const end = a.character_end_times_seconds[a.character_end_times_seconds.length - 1];
  return { mp3: 'voice/' + file.replace(/\.json$/, '.mp3'), words, end };
}
const norm = (s) => s.toLowerCase();
function findWord(words, word, occurrence) {
  let k = 0;
  for (const w of words) if (norm(w.w) === norm(word) && ++k === occurrence) return w;
  throw new Error('word not found: ' + word + ' #' + occurrence);
}
// Split point in the silence before a word, stepping back over articles and
// small words so that "el | teléfono" becomes "| el teléfono".
function splitBefore(words, w) {
  let i = w.i;
  while (i > 1 && SMALL.has(norm(words[i - 1].w)) && !/[,.:;?]$/.test(words[i - 2].token)) i--;
  if (i === 0) return words[0].s;
  return (words[i - 1].e + words[i].s) / 2;
}

let t = TITLE;
const scenes = [];
const voiceSegments = [];
const allBeats = [];
for (const sc of film.scenes) {
  const v = voice(sc.id);
  const beats = film.beats.filter((b) => b.scene === sc.id).map((b) => ({ ...b, w: b.anchor ? findWord(v.words, b.anchor[0], b.anchor[1]) : null }));
  const holds = (HOLDS[sc.id] || []).map(([w, occ, secs]) => {
    const word = findWord(v.words, w, occ);
    const next = v.words[word.i + 1];
    return { at: next ? (word.e + next.s) / 2 : v.end, secs };
  });
  const shift = (tv) => holds.filter((h) => h.at <= tv).reduce((s, h) => s + h.secs, 0);
  // Automatic pauses, beat after beat.
  const anchored = beats.filter((b) => b.w);
  for (let i = 0; i + 1 < anchored.length; i++) {
    const a = anchored[i], b = anchored[i + 1];
    const gap = (b.w.s + shift(b.w.s)) - (a.w.s + shift(a.w.s));
    const lack = need(a) - gap;
    if (lack > 0.02) holds.push({ at: splitBefore(v.words, b.w), secs: lack });
  }
  holds.sort((x, y) => x.at - y.at);
  const start = t;
  const map = (tv) => start + tv + shift(tv);
  let from = 0;
  for (const h of [...holds, { at: v.end + 0.3, secs: 0 }]) {
    voiceSegments.push({ file: v.mp3, a: from, b: h.at, at: map(from) });
    from = h.at;
  }
  for (const b of beats) allBeats.push({ ...b, T: b.w ? map(b.w.s) + 0.05 : start, w: undefined });
  const last = anchored[anchored.length - 1];
  const end = Math.max(map(v.end), last ? map(last.w.s) + 0.05 + need(last) : 0);
  scenes.push({ ...sc, start, end, v, map, holds: holds.length });
  t = end + GAP;
}
const beats = allBeats.sort((x, y) => x.T - y.T);

// Camera: where it looks for each beat.
const center = (b) => ({ x: b.x + b.w / 2, y: b.y + b.h / 2 });
const topBeats = beats.filter((b) => b.camera === 'top').map((b) => b.box);
const topBox = topBeats.length ? (() => {
  const x0 = Math.min(...topBeats.map((b) => b.x)), x1 = Math.max(...topBeats.map((b) => b.x + b.w));
  const y0 = Math.min(...topBeats.map((b) => b.y)), y1 = Math.max(...topBeats.map((b) => b.y + b.h));
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
})() : null;
function cameraFor(b) {
  if (b.kind === 'none' || b.zoom === 'wide') return { cx: UW / 2, cy: UH / 2, z: 1 };
  let z, c;
  if (b.camera === 'top') { z = 2.3; c = center(topBox); c.y += 60; }
  else { z = typeof b.zoom === 'number' ? b.zoom : 1.4; c = center(b.box); }
  const hw = UW / z / 2, hh = UH / z / 2;
  return { cx: Math.min(Math.max(c.x, hw), UW - hw), cy: Math.min(Math.max(c.y, hh), UH - hh), z };
}

const cam = [];
const cursor = [];
const stills = [];
const ripples = [], rings = [], lasers = [], sfx = [];
stills.push({ t: 0, file: beats[0].before || beats[0].after[0], fade: 0 });
const s1 = scenes[0];
cam.push({ start: s1.start, end: s1.end + 0.3, cx: UW / 2, cy: UH / 2 - 10, z: 1.06, ease: 'linear' });
let camFree = s1.end + 0.3;
let curFree = 0;
beats.forEach((b, i) => {
  if (b.kind === 'none') return;
  const next = beats[i + 1];
  const T = b.T;
  // A beat whose "before" still is not the one on screen (a quiet step between beats) switches first.
  const onScreen = stills.filter((s) => s.t <= T - 0.5).pop();
  if (b.before && onScreen && onScreen.file !== b.before && !stills.some((s) => s.file === b.before)) stills.push({ t: T - 0.6, file: b.before, fade: 0.25 });
  const target = cameraFor(b);
  const prev = cam[cam.length - 1];
  if (!prev || Math.abs(prev.cx - target.cx) > 2 || Math.abs(prev.cy - target.cy) > 2 || Math.abs(prev.z - target.z) > 0.01) {
    const end = T - 0.12;
    const start = Math.min(Math.max(camFree, T - 0.9), end - 0.3);
    cam.push({ start, end, ...target });
    camFree = end;
  }
  const c = center(b.box);
  const point = b.kind === 'show' ? { x: Math.min(b.box.x + b.box.w + 14, UW - 30), y: Math.min(c.y + 12, UH - 30) } : c;
  if (b.kind !== 'scan') {
    const end = T - 0.06;
    const start = Math.min(Math.max(curFree, T - 0.65), end - 0.3);
    cursor.push({ start, end, x: point.x, y: point.y });
    curFree = end;
  }
  const after = b.after || [];
  if (b.kind === 'click') {
    ripples.push({ t: T, x: c.x, y: c.y });
    sfx.push({ type: 'click', t: T });
    if (after[0]) stills.push({ t: T + 0.08, file: after[0], fade: 0 });
  } else if (b.kind === 'type') {
    ripples.push({ t: T, x: c.x, y: c.y });
    sfx.push({ type: 'click', t: T });
    stills.push({ t: T + 0.05, file: after[0], fade: 0 });
    const chars = after.slice(1);
    const until = next ? next.T - 0.4 : T + 1.5;
    const step = Math.min(0.075, Math.max(0.03, (until - (T + 0.15)) / Math.max(chars.length, 1)));
    chars.forEach((f, k) => {
      stills.push({ t: T + 0.15 + k * step, file: f, fade: 0 });
      if (k % 2 === 0) sfx.push({ type: 'key', t: T + 0.15 + k * step });
    });
  } else if (b.kind === 'scan') {
    lasers.push({ t: T, box: b.box });
    sfx.push({ type: 'beep', t: T + 0.1 });
    stills.push({ t: T + 0.08, file: after[0], fade: 0 });
    stills.push({ t: T + 0.3, file: after[1], fade: 0 });
  } else if (b.kind === 'show') {
    if (after[0]) stills.push({ t: T - 0.45, file: after[0], fade: 0.25 });
    const t1 = next ? Math.max(T + 0.9, Math.min(T + 1.9, next.T - 0.2)) : T + 2.2;
    rings.push({ t0: T - 0.05, t1, box: b.box });
  }
});
stills.sort((x, y) => x.t - y.t);

// Subtitles: cues up to 42 characters, broken at punctuation, inside one scene.
const subs = [];
for (const sc of scenes) {
  let cue = [];
  const emit = (ws) => subs.push({ t0: sc.map(ws[0].s) - 0.05, t1: sc.map(ws[ws.length - 1].e) + 0.25, text: ws.map((w) => w.token).join(' ') });
  const flush = () => { if (cue.length) emit(cue); cue = []; };
  sc.v.words.forEach((w, i) => {
    const text = [...cue, w].map((x) => x.token).join(' ');
    if (cue.length && text.length > 42) {
      let j = -1;
      for (let k = cue.length - 1; k >= 1; k--) if (/^(y|o)$/i.test(cue[k].token) || /,$/.test(cue[k - 1].token)) { j = k; break; }
      if (j > 0) { emit(cue.slice(0, j)); cue = cue.slice(j); } else flush();
    }
    cue.push(w);
    const len = cue.map((x) => x.token).join(' ').length;
    if (/[.:;?]$/.test(w.token) || (/,$/.test(w.token) && len >= 16) || i === sc.v.words.length - 1) flush();
  });
}
subs.forEach((s, i) => { if (subs[i + 1] && s.t1 > subs[i + 1].t0) s.t1 = subs[i + 1].t0; });

const last = scenes[scenes.length - 1];
const endCard = last.end + 0.5;
const timeline = {
  ui: { w: UW, h: UH, dsf: film.viewport.dsf },
  title: { end: TITLE, lines: film.title || ['Almacén', '', ''] },
  endCard: { start: endCard, lines: film.end || ['Almacén', '', ''] },
  total: endCard + END_CARD,
  scenes: scenes.map(({ id, label, num, start, end }) => ({ id, label, num, start, end })),
  stills, cam, cursor, ripples, rings, lasers, subs, sfx, voiceSegments,
};
writeFileSync(promo + 'timeline.json', JSON.stringify(timeline, null, 1));
console.log('total', timeline.total.toFixed(2), 's');
for (const s of scenes) console.log(`  ${s.id.padEnd(16)} ${s.start.toFixed(2).padStart(7)} - ${s.end.toFixed(2).padStart(7)}  pauses added: ${s.holds}`);
