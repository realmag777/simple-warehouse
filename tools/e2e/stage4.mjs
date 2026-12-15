// Stage 4 screen check: lots and expiry, "Caducan pronto", an adjustment
// "caducado" from a chosen lot, the stock count, orders and their receipt.
import { mkdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();
const product = (name) => `S.lists.products.items.find(p => p.name + (p.variant ? ' · ' + p.variant : '') === ${JSON.stringify(name)})`;

try {
  await page.open('http://127.0.0.1:8787/');
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelector("#list .list-empty, #list .row")');
  await page.eval(`(async () => {
    const sup = await api('POST', '/api/suppliers', { name: 'Nutri Levante Distribuciones S.L.', active: true });
    const sup2 = await api('POST', '/api/suppliers', { name: 'Deportes Mediterráneo S.L.', active: true });
    await api('POST', '/api/products', { name: 'Barrita Proteica', variant: 'Cacahuete', ean: '8400000000024', supplier_id: sup.id, cost_cents: 110, price_cents: 250, min_stock: 12, location: 'Mostrador', active: true });
    await api('POST', '/api/products', { name: 'Whey Isolate', variant: 'Chocolate 2 kg', ean: '8400000000017', supplier_id: sup.id, cost_cents: 3000, price_cents: 4990, min_stock: 3, target_stock: 8, location: 'Vitrina 2', active: true });
    await api('POST', '/api/products', { name: 'Guantes', variant: 'Talla M', ean: '8400000000031', supplier_id: sup2.id, cost_cents: 800, price_cents: 1900, min_stock: 2, location: 'Vitrina 2', active: true });
    await loadCatalog(); await reloadList(); await loadOverview();
  })()`);

  await c.step('a receipt with lots and expiry dates', async () => {
    await page.key('F3');
    await page.waitFor('document.querySelector(".editor input.scan")');
    await page.eval(`(() => { const s = document.querySelector('.editor-head select'); s.value = String(CAT.suppliers.find(x => x.name.startsWith('Nutri')).id); s.dispatchEvent(new Event('change')); })()`);
    // Two lines of the same bar with different lots: the second is added
    // as its own line once the first has a lot.
    await page.type('.editor input.scan', '8400000000024', { enter: true });
    c.ok(await page.eval('document.querySelectorAll(".editor thead th").length') === 7, 'lot and expiry columns');
    const soon = await page.eval('shiftDay(S.boot.today, 20)');
    const later = await page.eval('shiftDay(S.boot.today, 200)');
    await page.eval(`(() => { const r = document.querySelector('.editor tbody tr'); const set = (el, v, ev) => { el.value = v; el.dispatchEvent(new Event(ev)); };
      set(r.querySelector('input.qty'), '6', 'input'); set(r.querySelector('input.lot'), 'L-A', 'input'); set(r.querySelector('input[type=date]'), '${soon}', 'change'); })()`);
    await page.type('.editor input.scan', '8400000000024', { enter: true });
    await page.waitFor('document.querySelectorAll(".editor tbody tr").length === 2');
    await page.eval(`(() => { const r = document.querySelectorAll('.editor tbody tr')[1]; const set = (el, v, ev) => { el.value = v; el.dispatchEvent(new Event(ev)); };
      set(r.querySelector('input.qty'), '10', 'input'); set(r.querySelector('input.lot'), 'L-B', 'input'); set(r.querySelector('input[type=date]'), '${later}', 'change'); })()`);
    await page.type('.editor input.scan', '8400000000017', { enter: true });
    await page.eval(`(() => { const q = document.querySelectorAll('.editor tbody tr')[2].querySelector('input.qty'); q.value = '2'; q.dispatchEvent(new Event('input')); })()`);
    await page.shot(shots + 'stage4-receipt-lots.png');
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    c.ok((await page.eval('document.querySelector(".doc-lines").textContent')).includes('L-A'), 'lots on the document');
  });

  await c.step('"Caducan pronto" shows the lot expiring within 30 days', async () => {
    await page.click('#viewSwitch button', 'Productos');
    await page.click('#chips .chip', 'Caducan pronto');
    c.ok(await page.eval('S.visible.length') === 1 && await page.eval('S.visible[0].expiring') === 6, 'one product with 6 units expiring');
    await page.click('#list .row', 'Barrita');
    await page.waitFor('document.querySelector(".lots-panel")');
    c.ok(await page.eval('document.querySelectorAll(".lot-chip").length') === 2, 'two lots on the card');
    c.ok(await page.eval('document.querySelector(".lot-chip").classList.contains("soon")'), 'the near one is marked');
    await page.shot(shots + 'stage4-product-lots.png');
  });

  await c.step('a sale takes the oldest lot first', async () => {
    await page.eval(`(async () => { const p = ${product('Barrita Proteica · Cacahuete')}; await api('POST', '/api/documents', { kind: 'sale', date: S.boot.today, payment: 'cash', lines: [{ product_id: p.id, qty: 4 }] }); await reloadList('products'); })()`);
    const lots = await page.eval(`(async () => (await api('GET', '/api/products/' + ${product('Barrita Proteica · Cacahuete')}.id + '/lots')).lots.map(l => l.lot + ':' + l.qty_left).join(','))()`);
    c.ok(lots === 'L-A:2,L-B:10', 'lots after selling 4: ' + lots);
  });

  await c.step('an adjustment "caducado" picks the lot', async () => {
    await page.click('#viewSwitch button', 'Documentos');
    await page.click('#newItem');
    await page.click('.choice', 'Ajuste de stock');
    await page.waitFor('document.querySelector(".editor input.scan")');
    await page.eval(`(() => { const s = document.querySelectorAll('.editor-head select')[0]; s.value = 'caducado'; s.dispatchEvent(new Event('change')); })()`);
    await page.type('.editor input.scan', '8400000000024', { enter: true });
    await page.waitFor('document.querySelector(".editor select.lot-select") && document.querySelector(".editor select.lot-select").options.length === 3');
    await page.eval(`(() => { const s = document.querySelector('.editor select.lot-select'); s.value = s.options[1].value; s.dispatchEvent(new Event('change')); const q = document.querySelector('.editor tbody input.qty'); q.value = '2'; q.dispatchEvent(new Event('input')); })()`);
    await page.shot(shots + 'stage4-caducado.png');
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    const lots = await page.eval(`(async () => (await api('GET', '/api/products/' + ${product('Barrita Proteica · Cacahuete')}.id + '/lots')).lots.map(l => l.lot + ':' + l.qty_left).join(','))()`);
    c.ok(lots === 'L-B:10', 'the expiring lot is gone: ' + lots);
  });

  await c.step('a stock count by location records only the differences', async () => {
    await page.click('#newItem');
    await page.click('.choice', 'Recuento');
    await page.waitFor('document.querySelector(".count-pane")');
    await page.eval(`(() => { const s = document.querySelector('.count-pane .editor-head select'); s.value = 'location'; s.dispatchEvent(new Event('change')); })()`);
    await page.waitFor('document.querySelectorAll(".count-pane .editor-head select").length === 2');
    await page.eval(`(() => { const s = document.querySelectorAll('.count-pane .editor-head select')[1]; s.value = 'Vitrina 2'; s.dispatchEvent(new Event('change')); })()`);
    await page.waitFor('document.querySelectorAll(".count-pane tbody tr").length === 2');
    // Guantes 0 in the program, 1 found; whey 2 in the program, 2 found.
    await page.eval(`(() => { const rows = document.querySelectorAll('.count-pane tbody tr'); for (const r of rows) { const i = r.querySelector('input'); i.value = r.textContent.includes('Guantes') ? '1' : '2'; i.dispatchEvent(new Event('input')); } })()`);
    c.ok((await page.eval('document.querySelector(".count-pane .meta").textContent')).includes('Contados 2 de 2 · 1 con diferencia'), 'summary');
    const sheet = await page.eval(`(async () => { const r = await fetch('/api/print/count.pdf', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ title: 'Vitrina 2', ids: S.pane.products.map(p => p.id) }) }); return r.status + ' ' + r.headers.get('content-type'); })()`);
    c.ok(sheet === '200 application/pdf', 'count sheet PDF');
    await page.shot(shots + 'stage4-count.png');
    await page.click('.count-pane .card-actions .btn.primary');
    await page.waitFor('document.querySelector(".modal")');
    await page.click('.modal-foot .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    c.ok((await page.eval('document.querySelector("#cardPane h1").textContent')).startsWith('Recuento I'), 'count document');
    c.ok(await page.eval('document.querySelectorAll(".doc-lines tbody tr").length') === 1, 'one line (the gloves)');
    c.ok(await page.eval(product('Guantes · Talla M') + '.stock') === 1, 'gloves now 1');
  });

  await c.step('"Pedir" proposes what is under the minimum, per supplier', async () => {
    await page.click('#orderBtn');
    await page.waitFor('document.querySelector(".proposal-group")');
    const groups = await page.eval('Array.from(document.querySelectorAll(".proposal-group h2")).map(h => h.textContent)');
    c.ok(groups.join('|') === 'Deportes Mediterráneo S.L.|Nutri Levante Distribuciones S.L.', 'groups: ' + groups.join('|'));
    // Whey: 2 left, minimum 3, own target 8 -> 6.
    const qty = await page.eval(`(() => { const r = Array.from(document.querySelectorAll('.proposal-group tbody tr')).find(r => r.textContent.includes('Whey')); return r.querySelector('input.qty').value; })()`);
    c.ok(qty === '6', 'whey up to its target 8: ' + qty);
    await page.shot(shots + 'stage4-proposal.png');
    await page.eval(`Array.from(document.querySelectorAll('.proposal-group')).find(g => g.textContent.includes('Nutri')).querySelector('.btn.primary').click()`);
    await page.waitFor('S.pane && S.pane.kind === "document" && document.querySelector("#cardPane h1").textContent.startsWith("Pedido P")');
  });

  await c.step('an order becomes a receipt and is closed', async () => {
    await page.click('#cardPane .card-actions .btn', 'Recibir');
    await page.waitFor('S.pane.kind === "editor" && S.pane.data.order_id && document.querySelectorAll(".editor tbody tr").length > 0');
    const lines = await page.eval('S.pane.data.lines.length');
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document" && document.querySelector("#cardPane h1").textContent.startsWith("Recepción")');
    c.ok((await page.eval('document.querySelector("#cardPane .meta").textContent')).includes('Del pedido P'), 'receipt links its order');
    const orderId = await page.eval('S.lists.documents.items.find(d => d.kind === "order").id');
    await page.eval(`showDocument(${orderId})`);
    await page.waitFor('document.querySelector("#cardPane h1").textContent.startsWith("Pedido")');
    c.ok((await page.eval('document.querySelector("#cardPane .meta").textContent')).includes('Recibido'), 'order received (' + lines + ' lines)');
    await page.shot(shots + 'stage4-order.png');
  });

  c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
