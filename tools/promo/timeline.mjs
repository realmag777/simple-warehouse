// Builds the timeline of the tutorial video from the captured beats
// (run/promo/beats.json) and the voice files with their character timings
// (run/promo/voice/*.json): every click lands on the word that names it.
//
//   node tools/promo/timeline.mjs   ->  run/promo/timeline.json
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const promo = root + 'run/promo/';
const { beats: captured } = JSON.parse(readFileSync(promo + 'beats.json', 'utf8'));
const UW = 1440, UH = 810; // UI viewport in CSS px

const SCENES = [
  { id: 's1_intro', label: 'Almacén · lo básico en un minuto', num: '' },
  { id: 's2_proveedor', label: 'Proveedor nuevo', num: '1' },
  { id: 's3_recibir', label: 'Recibir mercancía', num: '2' },
  { id: 's4_vender', label: 'Vender', num: '3' },
  { id: 's5_cierre', label: 'Cada día, de un vistazo', num: '' },
];
const TITLE = 1.5;      // title card before the first word
const GAP = 0.5;        // silence between scenes
const END_CARD = 2.6;   // end card after the last word (the music decides the final length)
// Pauses inserted into the voice after a word, so the picture can finish what it shows.
const HOLDS = {
  s2_proveedor: [['correo', 1, 0.9]],
  s3_recibir: [['proveedor', 1, 0.25], ['lista', 1, 0.2], ['compra', 1, 0.5], ['recepción', 1, 0.35]],
  s4_vender: [['precio', 1, 0.2], ['Cobrar', 1, 0.3]],
};
// Anchor changes decided after hearing the voice: the name is typed from "Escribe".
const ANCHOR_FIX = { 's2_proveedor:nombre': ['Escribe', 1] };

// Words of a voice file with times, and the text tokens with punctuation.
function voice(sceneId) {
  const file = readdirSync(promo + 'voice').find((f) => f.startsWith(sceneId + '__') && f.endsWith('.json'));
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
  const tokens = j.text.split(/\s+/).filter(Boolean);
  if (tokens.length !== words.length) throw new Error(sceneId + ': tokens ' + tokens.length + ' vs words ' + words.length);
  words.forEach((w, i) => { w.token = tokens[i]; });
  const end = a.character_end_times_seconds[a.character_end_times_seconds.length - 1];
  return { mp3: 'voice/' + file.replace(/\.json$/, '.mp3'), words, end };
}
const norm = (s) => s.toLowerCase();
function findWord(words, word, occurrence) {
  let k = 0;
  for (const w of words) if (norm(w.w) === norm(word) && ++k === occurrence) return w;
  throw new Error('word not found: ' + word + ' #' + occurrence);
}

// Scene layout on the video clock.
let t = TITLE;
const scenes = [];
const voiceSegments = [];
for (const sc of SCENES) {
  const v = voice(sc.id);
  // Split points in the middle of the silence after each held word.
  const holds = (HOLDS[sc.id] || []).map(([w, occ, secs]) => {
    const i = v.words.indexOf(findWord(v.words, w, occ));
    const next = v.words[i + 1];
    return { at: next ? (v.words[i].e + next.s) / 2 : v.end, secs };
  }).sort((x, y) => x.at - y.at);
  const start = t;
  const map = (tv) => start + tv + holds.filter((h) => h.at <= tv).reduce((s, h) => s + h.secs, 0);
  // Voice pieces between split points.
  let from = 0;
  for (const h of [...holds, { at: v.end + 0.3, secs: 0 }]) {
    voiceSegments.push({ file: v.mp3, a: from, b: h.at, at: map(from) });
    from = h.at;
  }
  const end = map(v.end);
  scenes.push({ ...sc, start, end, v, map });
  t = end + GAP;
}

// Beats on the clock.
const beats = captured.map((b) => {
  const sc = scenes.find((s) => s.id === b.scene);
  let T = sc.start;
  if (b.anchor) {
    const [w, occ] = ANCHOR_FIX[b.scene + ':' + b.anchor[0]] || b.anchor;
    T = sc.map(findWord(sc.v.words, w, occ).s) + 0.05;
  }
  return { ...b, T };
});
// "el stock baja": the sold bar in the list, at the same place as after the receipt.
const stockRow = beats.find((b) => b.scene === 's3_recibir' && b.kind === 'show').box;
{
  const sc = scenes.find((s) => s.id === 's4_vender');
  beats.push({ scene: 's4_vender', kind: 'show', box: stockRow, after: [], T: sc.map(findWord(sc.v.words, 'baja', 1).s) + 0.05 });
}
beats.sort((x, y) => x.T - y.T);

// Camera: where it looks for each beat.
const center = (b) => ({ x: b.x + b.w / 2, y: b.y + b.h / 2 });
const topBox = (() => {
  const bs = beats.filter((b) => b.camera === 'top').map((b) => b.box);
  const x0 = Math.min(...bs.map((b) => b.x)), x1 = Math.max(...bs.map((b) => b.x + b.w));
  const y0 = Math.min(...bs.map((b) => b.y)), y1 = Math.max(...bs.map((b) => b.y + b.h));
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
})();
function cameraFor(b) {
  let z, c;
  if (b.kind === 'none') return { cx: UW / 2, cy: UH / 2, z: 1 };
  if (b.camera === 'top') { z = 2.3; c = center(topBox); c.y += 60; }
  else if (b.camera === 'form') { z = 1.6; c = center(b.box); }
  else if (b.camera === 'lines') { z = 1.6; c = center(b.box); }
  else if (b.kind === 'click' && (b.box.y < 60 || /Proveedores|Nuevo|Recibir|Vender/.test(b.anchor[0]))) return { cx: UW / 2, cy: UH / 2, z: 1 };
  else if (b.kind === 'scan') { z = 1.45; c = center(b.box); }
  else if (b.kind === 'show') { z = 1.55; c = center(b.box); }
  else { z = 1.35; c = center(b.box); }
  const hw = UW / z / 2, hh = UH / z / 2;
  return { cx: Math.min(Math.max(c.x, hw), UW - hw), cy: Math.min(Math.max(c.y, hh), UH - hh), z };
}

const cam = [];       // moves: { start, end, cx, cy, z }
const cursor = [];    // moves: { start, end, x, y }
const stills = [];    // { t, file, fade }
const ripples = [], rings = [], lasers = [], sfx = [];
stills.push({ t: 0, file: beats[0].before, fade: 0 });
// The intro drifts in slowly while the program is named.
const s1 = scenes[0];
cam.push({ start: s1.start, end: s1.end + 0.3, cx: UW / 2, cy: UH / 2 - 10, z: 1.06, ease: 'linear' });
let camFree = s1.end + 0.3;
let curFree = 0;
let cursorPos = { x: 880, y: 470 };
beats.forEach((b, i) => {
  if (b.kind === 'none') return;
  const next = beats[i + 1];
  const T = b.T;
  // Camera.
  const target = cameraFor(b);
  const prev = cam[cam.length - 1];
  if (!prev || Math.abs(prev.cx - target.cx) > 2 || Math.abs(prev.cy - target.cy) > 2 || Math.abs(prev.z - target.z) > 0.01) {
    const end = T - 0.12;
    const start = Math.min(Math.max(camFree, T - 0.85), end - 0.3);
    cam.push({ start, end, ...target });
    camFree = end;
  }
  // Cursor (not for the scanner, not for the figures pointed at).
  const c = center(b.box);
  const point = b.kind === 'show' ? { x: Math.min(b.box.x + b.box.w + 14, UW - 30), y: c.y + 12 } : c;
  if (b.kind !== 'scan') {
    const end = T - 0.06;
    const start = Math.min(Math.max(curFree, T - 0.65), end - 0.3);
    cursor.push({ start, end, x: point.x, y: point.y });
    curFree = end;
    cursorPos = point;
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
    const until = next ? next.T - 0.45 : T + 1.5;
    const step = Math.min(0.075, Math.max(0.025, (until - (T + 0.15)) / Math.max(chars.length, 1)));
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
      // Break before "y"/"o" or after a comma inside the cue, else before this word.
      let j = -1;
      for (let k = cue.length - 1; k >= 1; k--) if (/^(y|o)$/i.test(cue[k].token) || /,$/.test(cue[k - 1].token)) { j = k; break; }
      if (j > 0) { emit(cue.slice(0, j)); cue = cue.slice(j); } else flush();
    }
    cue.push(w);
    const len = cue.map((x) => x.token).join(' ').length;
    if (/[.:;]$/.test(w.token) || (/,$/.test(w.token) && len >= 16) || i === sc.v.words.length - 1) flush();
  });
}
subs.forEach((s, i) => { if (subs[i + 1] && s.t1 > subs[i + 1].t0) s.t1 = subs[i + 1].t0; });

const last = scenes[scenes.length - 1];
const endCard = last.end + 0.5;
const timeline = {
  ui: { w: UW, h: UH, dsf: 2 },
  title: { end: TITLE },
  endCard: { start: endCard },
  total: endCard + END_CARD,
  scenes: scenes.map(({ id, label, num, start, end }) => ({ id, label, num, start, end })),
  stills, cam, cursor, ripples, rings, lasers, subs, sfx, voiceSegments,
};
writeFileSync(promo + 'timeline.json', JSON.stringify(timeline, null, 1));
console.log('total', timeline.total.toFixed(2), 's; scenes', scenes.map((s) => `${s.id} ${s.start.toFixed(2)}-${s.end.toFixed(2)}`).join(', '));
console.log(subs.map((s) => `${s.t0.toFixed(2)} ${s.text}`).join('\n'));
