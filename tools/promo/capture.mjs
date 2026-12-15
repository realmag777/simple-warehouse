// Captures the real screens for the tutorial video on a throw-away copy of
// the seeded demo (port 8792, see tools/promo/README.md): a new supplier, a
// receipt with the scanner, a sale. Headless Edge, no window.
//
// Every "beat" is one action on screen: the still shown before it, the box
// of the element it acts on (CSS px of a 1440 x 810 viewport) and the stills
// that follow it (one per typed character when typing). The renderer places
// the beats on the voice timeline by their anchor words.
//
//   node tools/promo/capture.mjs [port]
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { launch } from '../e2e/cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const port = Number(process.argv[2] || 8792);
const dir = root + 'run/promo/stills/';
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const W = 1440, H = 810, DSF = 2;
const SUPPLIER = { name: 'Gym Nutrición Valencia S.L.', phone: '600 123 456', email: 'pedidos@example.com' };
const RECEIVE = { ean: '8400001000054', qty: '24', cost: '1,30' }; // Barrita Proteica · Chocolate, stock 0
const SELL = '8400001000054';

const page = await launch({ width: W, height: H, port: 9353 });
await page.send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: DSF, mobile: false });
let n = 0;
async function still(label) {
  await sleep(120);
  const file = `${String(n++).padStart(3, '0')}-${label}.png`;
  await page.shot(dir + file);
  return file;
}
async function box(selector, text) {
  const r = await page.eval(`(() => {
    const all = Array.from(document.querySelectorAll(${JSON.stringify(selector)}));
    const el = ${text ? `all.find((e) => e.textContent.includes(${JSON.stringify(text)}))` : 'all[0]'};
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return { x: r.x, y: r.y, w: r.width, h: r.height };
  })()`);
  if (!r) throw new Error('no element ' + selector + ' ' + (text || ''));
  return r;
}
const beats = [];
let current = null;
function beat(b) { beats.push({ before: current, ...b }); }

// Type text one character at a time, a still after each one.
async function typeSlow(selector, text, label) {
  await page.eval(`(() => { const el = document.querySelector(${JSON.stringify(selector)}); el.focus(); el.select && el.select(); })()`);
  const frames = [await still(label + '-focus')];
  for (let i = 0; i < text.length; i++) {
    await page.send('Input.insertText', { text: text[i] });
    frames.push(await still(`${label}-${i}`));
  }
  return frames;
}

try {
  await page.goto(`http://127.0.0.1:${port}/`);
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelectorAll("#list .row").length > 5');
  // A backup first, so the top bar shows a green "Copia" badge instead of "Sin copias todavía".
  await page.click('#settingsBtn');
  await page.click('.set-nav button', 'Copias de seguridad');
  await page.waitFor('document.querySelector(".set-content .btn.primary")');
  await page.click('.set-content .btn.primary', 'Hacer copia ahora');
  await page.waitFor('document.querySelector("#toast.ok")', 30000);
  await page.key('Escape');
  await page.eval('refreshStatus()');
  await page.waitFor('document.querySelector("#backupIndicator").classList.contains("green")');
  await page.waitFor('document.querySelector("#toast").hidden', 10000).catch(() => {});

  // s1: the program as it opens.
  current = await still('main');
  beat({ scene: 's1_intro', kind: 'none', after: [], camera: 'wide' });

  // s2: a new supplier.
  let b = await box('#viewSwitch button', 'Proveedores');
  await page.click('#viewSwitch button', 'Proveedores');
  await sleep(300);
  let after = await still('suppliers');
  beat({ scene: 's2_proveedor', anchor: ['Proveedores', 1], kind: 'click', box: b, after: [after] });
  current = after;

  b = await box('#newItem');
  await page.click('#newItem');
  await page.waitFor('document.querySelector("#cardPane [data-k=name]")');
  after = await still('supplier-new');
  beat({ scene: 's2_proveedor', anchor: ['Nuevo', 1], kind: 'click', box: b, after: [after] });
  current = after;

  for (const [k, word] of [['name', 'nombre'], ['phone', 'teléfono'], ['email', 'correo']]) {
    const sel = `#cardPane [data-k=${k}]`;
    b = await box(sel);
    const frames = await typeSlow(sel, SUPPLIER[k], 'sup-' + k);
    beat({ scene: 's2_proveedor', anchor: [word, 1], kind: 'type', box: b, after: frames, camera: 'form' });
    current = frames[frames.length - 1];
  }

  b = await box('#cardPane .btn.primary');
  await page.click('#cardPane .btn.primary');
  await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Gym Nutrición")');
  after = await still('supplier-saved');
  beat({ scene: 's2_proveedor', anchor: ['Guardar', 1], kind: 'click', box: b, after: [after] });
  current = after;

  // s3: receive goods.
  b = await box('#receiveBtn');
  await page.click('#receiveBtn');
  await page.waitFor('document.querySelector(".editor input.scan")');
  after = await still('receipt-new');
  beat({ scene: 's3_recibir', anchor: ['Recibir', 1], kind: 'click', box: b, after: [after] });
  current = after;

  b = await box('.editor-head select');
  await page.eval(`(() => { const s = document.querySelector('.editor-head select');
    s.value = String(CAT.suppliers.find((x) => x.name.startsWith('Gym Nutrición')).id); s.dispatchEvent(new Event('change')); })()`);
  await sleep(300);
  after = await still('receipt-supplier');
  beat({ scene: 's3_recibir', anchor: ['proveedor', 1], kind: 'click', box: b, after: [after] });
  current = after;

  b = await box('.editor input.scan');
  await page.eval(`document.querySelector('.editor input.scan').focus()`);
  await page.send('Input.insertText', { text: RECEIVE.ean });
  const code = await still('receipt-code');
  await page.key('Enter');
  await page.waitFor('document.querySelector(".editor tbody tr")');
  after = await still('receipt-line');
  beat({ scene: 's3_recibir', anchor: ['lector', 1], kind: 'scan', box: b, after: [code, after] });
  current = after;

  b = await box('.editor tbody tr input.qty');
  let frames = await typeSlow('.editor tbody tr input.qty', RECEIVE.qty, 'rec-qty');
  beat({ scene: 's3_recibir', anchor: ['unidades', 1], kind: 'type', box: b, after: frames, camera: 'lines' });
  current = frames[frames.length - 1];

  b = await box('.editor tbody tr input.money');
  frames = await typeSlow('.editor tbody tr input.money', RECEIVE.cost, 'rec-cost');
  beat({ scene: 's3_recibir', anchor: ['precio', 1], kind: 'type', box: b, after: frames, camera: 'lines' });
  current = frames[frames.length - 1];

  b = await box('.editor .card-actions .btn.primary');
  await page.click('.editor .card-actions .btn.primary');
  await page.waitFor('S.pane && S.pane.kind === "document"');
  await sleep(300);
  after = await still('receipt-saved');
  beat({ scene: 's3_recibir', anchor: ['Guardar', 1], kind: 'click', box: b, after: [after] });
  current = after;

  // "El stock sube solo": the product in the list, now with 24.
  await page.click('#viewSwitch button', 'Productos');
  await page.eval(`(() => { const s = document.querySelector('#search'); s.value = 'barrita proteica'; s.dispatchEvent(new Event('input')); })()`);
  await sleep(600);
  b = await box('#list .row', 'Chocolate');
  after = await still('stock-up');
  beat({ scene: 's3_recibir', anchor: ['stock', 1], kind: 'show', box: b, after: [after] });
  current = after;

  // s4: a sale.
  b = await box('#sellBtn');
  await page.click('#sellBtn');
  await page.waitFor('document.querySelector(".sale input.scan")');
  after = await still('sale-new');
  beat({ scene: 's4_vender', anchor: ['Vender', 2], kind: 'click', box: b, after: [after] });
  current = after;

  b = await box('.sale input.scan');
  await page.eval(`document.querySelector('.sale input.scan').focus()`);
  await page.send('Input.insertText', { text: SELL });
  const saleCode = await still('sale-code');
  await page.key('Enter');
  await page.waitFor('document.querySelector(".sale tbody tr")');
  after = await still('sale-line');
  beat({ scene: 's4_vender', anchor: ['Escanea', 1], kind: 'scan', box: b, after: [saleCode, after] });
  current = after;

  b = await box('.sale tbody tr');
  beat({ scene: 's4_vender', anchor: ['precio', 1], kind: 'show', box: b, after: [] });

  b = await box('.pay-btn', 'Tarjeta');
  await page.click('.pay-btn', 'Tarjeta');
  after = await still('sale-card');
  beat({ scene: 's4_vender', anchor: ['tarjeta', 1], kind: 'click', box: b, after: [after] });
  current = after;

  b = await box('.sale .charge');
  await page.click('.sale .charge');
  await page.waitFor('document.querySelector(".last-sale")');
  await sleep(400);
  after = await still('sale-done');
  beat({ scene: 's4_vender', anchor: ['Cobrar', 1], kind: 'click', box: b, after: [after] });
  current = after;

  b = await box('.last-sale');
  beat({ scene: 's4_vender', anchor: ['Listo', 1], kind: 'show', box: b, after: [] });

  // s5: the figures on top.
  await page.waitFor('document.querySelector("#toast").hidden', 10000).catch(() => {});
  after = await still('end');
  current = after;
  const figs = await page.eval(`Array.from(document.querySelectorAll('#figures .figure')).map((f) => { const r = f.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, label: f.querySelector('.label').textContent }; })`);
  const today = figs.find((f) => f.label === 'Ventas hoy');
  const low = figs.find((f) => f.label === 'Stock bajo');
  beat({ scene: 's5_cierre', anchor: ['ventas', 1], kind: 'show', box: today, after: [], camera: 'top' });
  beat({ scene: 's5_cierre', anchor: ['acabando', 1], kind: 'show', box: low, after: [], camera: 'top' });

  writeFileSync(root + 'run/promo/beats.json', JSON.stringify({ viewport: { w: W, h: H, dsf: DSF }, beats }, null, 1));
  console.log(`${beats.length} beats, ${n} stills; console errors: ${page.consoleErrors.length}`);
} finally {
  await page.close();
}
