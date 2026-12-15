// Captures the real screens of the full step-by-step guide on a throw-away
// copy of the seeded demo (port 8792, see README.md): supplier, product,
// receiving with and without the scanner, selling with and without it,
// documents, an adjustment, a customer return, an order, a stock count.
// Headless Edge, no window. The first 1-minute cut is at git tag promo-es-v1.
//
// Every "beat" is one action on screen: the still shown before it, the box
// of the element it acts on (CSS px of a 1440 x 810 viewport) and the stills
// that follow it (one per typed character when typing). timeline.mjs places
// the beats on the voice by their anchor words.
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
// A valid EAN-13 for the new product.
const ean13 = (base) => base + ((10 - [...base].reduce((s, d, i) => s + Number(d) * (i % 2 ? 3 : 1), 0) % 10) % 10);
const SHAKER_EAN = ean13('843700012345');

const SCENES = [
  { id: 's0x_intro', label: 'Almacén · guía paso a paso', num: '' },
  { id: 's2_proveedor', label: 'Proveedor nuevo', num: '1' },
  { id: 's2b_producto', label: 'Producto nuevo', num: '2' },
  { id: 's3_recibir', label: 'Recibir mercancía con lector', num: '3' },
  { id: 's3b_manual', label: 'Recibir sin lector', num: '4' },
  { id: 's4_vender', label: 'Vender con lector', num: '5' },
  { id: 's4b_manual', label: 'Vender sin lector', num: '6' },
  { id: 's5b_documentos', label: 'Documentos', num: '7' },
  { id: 's6_ajuste', label: 'Ajuste de stock', num: '8' },
  { id: 's7_devolucion', label: 'Devolución de un cliente', num: '9' },
  { id: 's8_pedido', label: 'Pedido a proveedor', num: '10' },
  { id: 's9_recuento', label: 'Recuento', num: '11' },
  { id: 's5_cierre', label: 'Cada día, de un vistazo', num: '' },
];

const page = await launch({ width: W, height: H, port: 9353 });
await page.send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: DSF, mobile: false });
let n = 0;
async function still(label) {
  await sleep(150);
  const file = `${String(n++).padStart(3, '0')}-${label}.png`;
  await page.shot(dir + file);
  return file;
}
// Element box by selector (optionally the first whose text contains `text`), or a JS expression returning an element.
async function box(selector, text) {
  const find = selector.startsWith('js:') ? selector.slice(3)
    : `(() => { const all = Array.from(document.querySelectorAll(${JSON.stringify(selector)})); return ${text ? `all.find((e) => e.textContent.includes(${JSON.stringify(text)}))` : 'all[0]'}; })()`;
  const r = await page.eval(`(() => { const el = ${find}; if (!el) return null; el.scrollIntoView({ block: 'nearest' }); const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`);
  if (!r) throw new Error('no element ' + selector + ' ' + (text || ''));
  return r;
}
const union = (a, b) => { const x = Math.min(a.x, b.x), y = Math.min(a.y, b.y); return { x, y, w: Math.max(a.x + a.w, b.x + b.w) - x, h: Math.max(a.y + a.h, b.y + b.h) - y }; };
const beats = [];
let current = null;
let scene = null;
function beat(b) {
  beats.push({ scene, before: current, ...b });
  if (b.after && b.after.length) current = b.after[b.after.length - 1];
}
const elExpr = (selector, text) => `(() => { const all = Array.from(document.querySelectorAll(${JSON.stringify(selector)})); return ${text ? `all.find((e) => e.textContent.includes(${JSON.stringify(text)}))` : 'all[0]'}; })()`;

async function click(anchor, selector, text, { zoom, wait, label = 'click' } = {}) {
  const b = await box(selector, text);
  await page.eval(`(() => { const el = ${selector.startsWith('js:') ? selector.slice(3) : elExpr(selector, text)}; el.click(); })()`);
  await sleep(300);
  if (wait) await page.waitFor(wait, 15000);
  beat({ anchor, kind: 'click', box: b, zoom, after: [await still(label)] });
}
async function type(anchor, selector, text, { zoom, label = 'type', enter = false } = {}) {
  const b = await box(selector);
  await page.eval(`(() => { const el = document.querySelector(${JSON.stringify(selector)}); el.focus(); el.select && el.select(); })()`);
  const frames = [await still(label + '-focus')];
  for (let i = 0; i < text.length; i++) {
    await page.send('Input.insertText', { text: text[i] });
    frames.push(await still(`${label}-${i}`));
  }
  if (enter) { await page.key('Enter'); frames.push(await still(label + '-enter')); }
  beat({ anchor, kind: 'type', box: b, zoom, after: frames });
}
async function select(anchor, selector, value, { zoom, nth = 0, label = 'select' } = {}) {
  const b = await box(`js:document.querySelectorAll(${JSON.stringify(selector)})[${nth}]`);
  await page.eval(`(() => { const s = document.querySelectorAll(${JSON.stringify(selector)})[${nth}]; s.value = ${JSON.stringify(String(value))};
    s.dispatchEvent(new Event('input', { bubbles: true })); s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await sleep(400);
  beat({ anchor, kind: 'click', box: b, zoom, after: [await still(label)] });
}
async function pick(anchor, text, { zoom, label = 'pick' } = {}) {
  await page.waitFor(`Array.from(document.querySelectorAll('.picker-list:not([hidden]) .picker-row')).some((r) => r.textContent.includes(${JSON.stringify(text)}))`);
  const sel = `js:Array.from(document.querySelectorAll('.picker-list:not([hidden]) .picker-row')).find((r) => r.textContent.includes(${JSON.stringify(text)}))`;
  const b = await box(sel);
  await page.eval(`${sel.slice(3)}.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }))`);
  await sleep(400);
  beat({ anchor, kind: 'click', box: b, zoom, after: [await still(label)] });
}
async function scan(anchor, selector, code, { zoom, wait } = {}) {
  const b = await box(selector);
  await page.eval(`document.querySelector(${JSON.stringify(selector)}).focus()`);
  await page.send('Input.insertText', { text: code });
  const codeStill = await still('scan-code');
  await page.key('Enter');
  if (wait) await page.waitFor(wait);
  beat({ anchor, kind: 'scan', box: b, zoom, after: [codeStill, await still('scan-done')] });
}
async function show(anchor, b, { zoom, camera, still: s } = {}) {
  beat({ anchor, kind: 'show', box: b, zoom, camera, after: s ? [s] : [] });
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

  // Intro: the program as it opens.
  scene = 's0x_intro';
  current = await still('main');
  beat({ kind: 'none', after: [] });

  // 1. A new supplier.
  scene = 's2_proveedor';
  await click(['Proveedores', 1], '#viewSwitch button', 'Proveedores', { zoom: 'wide' });
  await click(['Nuevo', 1], '#newItem', null, { zoom: 'wide', wait: 'document.querySelector("#cardPane [data-k=name]")' });
  await type(['Escribe', 1], '#cardPane [data-k=name]', 'Gym Nutrición Valencia S.L.', { zoom: 1.6 });
  await type(['teléfono', 1], '#cardPane [data-k=phone]', '600 123 456', { zoom: 1.6 });
  await type(['correo', 1], '#cardPane [data-k=email]', 'pedidos@example.com', { zoom: 1.6 });
  await click(['Guardar', 1], '#cardPane .btn.primary', null, { zoom: 1.35, wait: 'document.querySelector("#cardPane h1").textContent.includes("Gym Nutrición")' });

  // 2. A new product.
  scene = 's2b_producto';
  await click(['Productos', 1], '#viewSwitch button', 'Productos', { zoom: 'wide' });
  await click(['Nuevo', 1], '#newItem', null, { zoom: 'wide', wait: 'document.querySelector("#cardPane [data-k=name]")' });
  await type(['nombre', 1], '#cardPane [data-k=name]', 'Shaker Sparta Club', { zoom: 1.5 });
  await type(['marca', 1], '#cardPane [data-k=brand]', 'Sparta', { zoom: 1.5 });
  await type(['tamaño', 1], '#cardPane [data-k=variant]', 'Negro 700 ml', { zoom: 1.5 });
  const cat = await page.eval(`CAT.categories.find((c) => c.name === 'Accesorios').id`);
  await select(['categoría', 1], '#cardPane [data-k=category_id]', cat, { zoom: 1.5 });
  const gym = await page.eval(`CAT.suppliers.find((s) => s.name.startsWith('Gym Nutrición')).id`);
  await select(['proveedor', 1], '#cardPane [data-k=supplier_id]', gym, { zoom: 1.5 });
  await type(['código', 1], '#cardPane [data-k=ean]', SHAKER_EAN, { zoom: 1.5 });
  await type(['compra', 1], '#cardPane [data-k=cost_cents]', '3,50', { zoom: 1.5 });
  await type(['venta', 1], '#cardPane [data-k=price_cents]', '9,90', { zoom: 1.5 });
  await show(['margen', 1], await box('#marginBox'), { zoom: 1.5 });
  await type(['mínimo', 1], '#cardPane [data-k=min_stock]', '5', { zoom: 1.5 });
  await type(['dónde', 1], '#cardPane [data-k=location]', 'Mostrador', { zoom: 1.5 });
  await click(['Guardar', 1], '#cardPane .btn.primary', null, { zoom: 1.35, wait: 'document.querySelector("#cardPane h1").textContent.includes("Shaker")' });

  // 3. Receive with the scanner: the new shaker.
  scene = 's3_recibir';
  await click(['Recibir', 1], '#receiveBtn', null, { zoom: 'wide', wait: 'document.querySelector(".editor input.scan")' });
  await select(['proveedor', 1], '.editor-head select', gym, { zoom: 1.5 });
  await scan(['lector', 1], '.editor input.scan', SHAKER_EAN, { zoom: 1.45, wait: 'document.querySelector(".editor tbody tr")' });
  await type(['unidades', 1], '.editor tbody tr input.qty', '12', { zoom: 1.6 });
  await type(['precio', 1], '.editor tbody tr input.money', '3,40', { zoom: 1.6 });
  await click(['Guardar', 1], '.editor .card-actions .btn.primary', null, { zoom: 1.35, wait: 'S.pane && S.pane.kind === "document"' });
  await page.click('#viewSwitch button', 'Productos');
  await page.eval(`(() => { const s = document.querySelector('#search'); s.value = 'shaker'; s.dispatchEvent(new Event('input')); })()`);
  await sleep(600);
  await show(['stock', 1], await box('#list .row', 'Shaker'), { zoom: 1.6, still: await still('stock-up') });

  // 4. Receive without the scanner: search by name.
  scene = 's3b_manual';
  await click(['Recibir', 1], '#receiveBtn', null, { zoom: 'wide', wait: 'document.querySelector(".editor input.scan")' });
  const costa = await page.eval(`CAT.suppliers.find((s) => s.name.startsWith('Suplementos Costa')).id`);
  await select(['proveedor', 1], '.editor-head select', costa, { zoom: 1.45 });
  await type(['escribe', 1], '.editor input.scan', 'creatina', { zoom: 1.35 });
  await pick(['lista', 1], 'Creapure · 300 g', { zoom: 1.35 });
  await show(['Producto', 2], await box('.picker-row-wrap .btn'), { zoom: 1.5 });
  await type(['cantidad', 1], '.editor tbody tr input.qty', '4', { zoom: 1.6 });
  await show(['precio', 1], await box('.editor tbody tr input.money'), { zoom: 1.6 });
  await click(['Guardar', 1], '.editor .card-actions .btn.primary', null, { zoom: 1.35, wait: 'S.pane && S.pane.kind === "document"' });

  // 5. Sell with the scanner: the shaker.
  scene = 's4_vender';
  await click(['Vender', 2], '#sellBtn', null, { zoom: 'wide', wait: 'document.querySelector(".sale input.scan")' });
  await scan(['Escanea', 1], '.sale input.scan', SHAKER_EAN, { zoom: 1.4, wait: 'document.querySelector(".sale tbody tr")' });
  await show(['precio', 1], await box('.sale tbody tr'), { zoom: 1.4 });
  await click(['tarjeta', 1], '.pay-btn', 'Tarjeta', { zoom: 1.5 });
  await click(['Cobrar', 1], '.sale .charge', null, { zoom: 1.5, wait: 'document.querySelector(".last-sale")' });
  await show(['Listo', 1], await box('.last-sale'), { zoom: 1.4 });
  await page.click('#viewSwitch button', 'Productos');
  await page.eval(`(() => { const s = document.querySelector('#search'); s.value = 'shaker'; s.dispatchEvent(new Event('input')); })()`);
  await sleep(600);
  await show(['baja', 1], await box('#list .row', 'Shaker'), { zoom: 1.6, still: await still('stock-down') });

  // 6. Sell without the scanner: two bars paid in cash, with change.
  scene = 's4b_manual';
  await type(['escribe', 1], '.sale input.scan', 'barrita cacahuete', { zoom: 1.4 });
  await pick(['elige', 1], 'Barrita Proteica · Cacahuete', { zoom: 1.4 });
  await click(['más', 1], 'js:Array.from(document.querySelectorAll(".sale tbody tr .step")).pop()', null, { zoom: 1.5 });
  await click(['efectivo', 1], '.pay-btn', 'Efectivo', { zoom: 1.5 });
  await page.waitFor(`Array.from(document.querySelectorAll('.sale label.mini')).some((l) => l.textContent.includes('Entregado'))`);
  await page.eval(`(() => { const l = Array.from(document.querySelectorAll('.sale label.mini')).find((x) => x.textContent.includes('Entregado')); l.querySelector('input').id = 'givenField'; })()`);
  await type(['entrega', 1], '#givenField', '10', { zoom: 1.5 });
  await show(['cambio', 1], await box(`js:Array.from(document.querySelectorAll('.sale label.mini')).find((x) => x.textContent.includes('Entregado'))`), { zoom: 1.5 });
  await click(['Cobrar', 1], '.sale .charge', null, { zoom: 1.5, wait: 'document.querySelector(".last-sale") && document.querySelector(".last-sale").textContent.includes("Efectivo")' });

  // 7. Documents.
  scene = 's5b_documentos';
  await click(['Documentos', 1], '#viewSwitch button', 'Documentos', { zoom: 'wide' });
  await show(['filtros', 1], await box('#chips'), { zoom: 1.6 });
  await click(['recepciones', 1], '#chips button', 'Recepciones', { zoom: 1.6 });
  await click(['Pulsa', 1], '#list .row', null, { zoom: 1.2, wait: 'S.pane && S.pane.kind === "document"' });
  await show(['imprimes', 1], union(await box('#cardPane .card-actions .btn', 'PDF'), await box('#cardPane .card-actions .btn', 'Imprimir')), { zoom: 1.5 });
  await show(['Anular', 1], await box('#cardPane .card-actions .btn.danger'), { zoom: 1.5 });

  // 8. An adjustment: two broken bottles of water.
  scene = 's6_ajuste';
  await click(['Nuevo', 1], '#newItem', null, { zoom: 'wide', wait: 'document.querySelector(".modal .choice")' });
  await click(['Ajuste', 2], '.modal .choice', 'Ajuste de stock', { zoom: 1.3, wait: 'document.querySelector(".editor input.scan")' });
  await select(['motivo', 1], '.editor-head select', 'merma', { zoom: 1.45 });
  await type(['busca', 1], '.editor input.scan', 'agua 500', { zoom: 1.35 });
  await pick(['producto', 1], 'Agua Mineral · 500 ml', { zoom: 1.35 });
  await type(['unidades', 1], '.editor tbody tr input.qty', '2', { zoom: 1.6 });
  await click(['Guardar', 1], '.editor .card-actions .btn.primary', null, { zoom: 1.35, wait: 'S.pane && S.pane.kind === "document"' });
  await show(['apuntado', 1], await box('#cardPane .card-head'), { zoom: 1.3 });

  // 9. A customer brings one bar back.
  scene = 's7_devolucion';
  await page.click('#chips button', 'Ventas');
  await sleep(500);
  current = await still('sales-list');
  await click(['abre', 1], '#list .row', null, { zoom: 1.2, wait: 'S.pane && S.pane.kind === "document" && document.querySelector("#cardPane h1").textContent.startsWith("Venta")' });
  await click(['Devolución', 1], '#cardPane .btn.danger', 'Devolución', { zoom: 1.35, wait: 'document.querySelector(".modal tbody input.qty")' });
  await page.eval(`document.querySelector('.modal tbody input.qty').id = 'retQty'; document.querySelector('.modal input.grow').id = 'retReason';`);
  await type(['Marca', 1], '#retQty', '1', { zoom: 1.5 });
  await type(['motivo', 1], '#retReason', 'No le gustó el sabor', { zoom: 1.5 });
  await click(['confirma', 1], '.modal-foot .btn.primary', null, { zoom: 1.35, wait: 'S.pane && S.pane.kind === "document" && document.querySelector("#cardPane h1").textContent.startsWith("Devolución")' });
  await show(['stock', 1], await box('#cardPane .card-head'), { zoom: 1.3 });

  // 10. An order to a supplier, then received.
  scene = 's8_pedido';
  await click(['Pedir', 1], '#orderBtn', null, { zoom: 'wide', wait: 'document.querySelector(".proposal-group")' });
  await page.eval(`(() => { const g = Array.from(document.querySelectorAll('.proposal-group')).find((x) => x.textContent.includes('Barrita Proteica')) || document.querySelector('.proposal-group'); g.id = 'propGroup'; g.querySelector('input.qty').id = 'propQty'; })()`);
  await show(['propone', 1], await box('#propGroup'), { zoom: 1.25 });
  await type(['Revisa', 1], '#propQty', '12', { zoom: 1.5 });
  await click(['Crear', 1], '#propGroup .btn.primary', null, { zoom: 1.35, wait: 'S.pane && S.pane.kind === "document" && document.querySelector("#cardPane h1").textContent.startsWith("Pedido")' });
  await click(['Recibir', 1], '#cardPane .card-actions .btn', 'Recibir', { zoom: 1.35, wait: 'S.pane.kind === "editor" && document.querySelectorAll(".editor tbody tr").length > 0' });
  await show(['sola', 1], await box('.editor .editor-lines'), { zoom: 1.2 });
  await click(['guardarla', 1], '.editor .card-actions .btn.primary', null, { zoom: 1.35, wait: 'S.pane && S.pane.kind === "document"' });

  // 11. A stock count of the fridge.
  scene = 's9_recuento';
  await page.click('#viewSwitch button', 'Documentos');
  await sleep(400);
  current = await still('docs-before-count');
  await click(['Nuevo', 1], '#newItem', null, { zoom: 'wide', wait: 'document.querySelector(".modal .choice")' });
  await click(['Recuento', 1], '.modal .choice', 'Recuento', { zoom: 1.3, wait: 'document.querySelector(".count-pane")' });
  await select(['ubicación', 1], '.count-pane .editor-head select', 'location', { zoom: 1.5 });
  await page.waitFor('document.querySelectorAll(".count-pane .editor-head select").length === 2');
  await select(['nevera', 1], '.count-pane .editor-head select', 'Nevera', { zoom: 1.5, nth: 1 });
  await page.waitFor('document.querySelectorAll(".count-pane tbody tr").length > 2');
  // The first bottle counts right; the second is one short.
  const rows = await page.eval(`Array.from(document.querySelectorAll('.count-pane tbody tr')).slice(0, 2).map((r, i) => { r.querySelector('input').id = 'cnt' + i; return Number(r.children[2].textContent); })`);
  await type(['escribe', 1], '#cnt0', String(rows[0]), { zoom: 1.4 });
  await type(['cuentas', 1], '#cnt1', String(rows[1] - 1), { zoom: 1.4 });
  await show(['diferencias', 1], await box(`js:document.querySelector('#cnt1').closest('tr')`), { zoom: 1.4 });
  await click(['Confirmar', 1], '.count-pane .card-actions .btn.primary', null, { zoom: 1.35, wait: 'document.querySelector(".modal .modal-foot")' });
  await click(['corregido', 1], '.modal-foot .btn.primary', null, { zoom: 1.2, wait: 'S.pane && S.pane.kind === "document"' });

  // Close: the figures on top.
  scene = 's5_cierre';
  await page.waitFor('document.querySelector("#toast").hidden', 10000).catch(() => {});
  current = await still('end');
  const figs = await page.eval(`Array.from(document.querySelectorAll('#figures .figure')).map((f) => { const r = f.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, label: f.querySelector('.label').textContent }; })`);
  await show(['ventas', 1], figs.find((f) => f.label === 'Ventas hoy'), { camera: 'top' });
  await show(['acabando', 1], figs.find((f) => f.label === 'Stock bajo'), { camera: 'top' });

  writeFileSync(root + 'run/promo/beats.json', JSON.stringify({
    viewport: { w: W, h: H, dsf: DSF },
    scenes: SCENES,
    title: ['Almacén', 'Guía paso a paso', 'Sparta Club'],
    end: ['Almacén', 'Proveedores · Productos · Recibir · Vender · Documentos', 'Sparta Club'],
    beats,
  }, null, 1));
  console.log(`${beats.length} beats, ${n} stills; console errors: ${page.consoleErrors.length} ${page.consoleErrors.join(' | ')}`);
} finally {
  await page.close();
}
