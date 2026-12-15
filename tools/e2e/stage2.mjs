// Stage 2 screen check: receipts with the scanner, average cost, adjustments,
// returns to the supplier, the document list and card, cancel, same-day edit,
// PDFs and the valued stock list.
import { mkdirSync, existsSync, readdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();

const product = (name) => `S.lists.products.items.find(p => p.name + (p.variant ? ' · ' + p.variant : '') === ${JSON.stringify(name)})`;

try {
  await page.goto('http://127.0.0.1:8787/');
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelector("#list .list-empty, #list .row")');

  // Catalog through the API (stage 1 checked the screens).
  await page.eval(`(async () => {
    const cat = await api('POST', '/api/categories', { name: 'Proteína' });
    const bars = await api('POST', '/api/categories', { name: 'Barritas y snacks' });
    const sup = await api('POST', '/api/suppliers', { name: 'Nutri Levante Distribuciones S.L.', nif: 'B00000000', active: true });
    await api('POST', '/api/products', { name: 'Whey Isolate', variant: 'Chocolate 2 kg', ean: '8400000000017', category_id: cat.id, supplier_id: sup.id, cost_cents: 3000, price_cents: 4990, min_stock: 3, active: true });
    await api('POST', '/api/products', { name: 'Barrita Proteica', variant: 'Cacahuete', ean: '8400000000024', category_id: bars.id, supplier_id: sup.id, cost_cents: 110, price_cents: 250, min_stock: 12, active: true });
    await loadCatalog(); await reloadList();
  })()`);

  await c.step('F3 opens a receipt; scanning adds lines and raises quantities', async () => {
    await page.key('F3');
    await page.waitFor('document.querySelector(".editor input.scan")');
    await page.eval(`(() => { const s = document.querySelector('.editor-head select'); s.value = String(CAT.suppliers[0].id); s.dispatchEvent(new Event('change')); })()`);
    await page.eval(`(() => { const i = document.querySelectorAll('.editor-head input')[1]; i.value = 'ALB-7781'; i.dispatchEvent(new Event('input')); })()`);
    for (const code of ['8400000000017', '8400000000017', '8400000000024']) {
      await page.type('.editor input.scan', code, { enter: true });
      await sleep(150);
    }
    const lines = await page.eval('S.pane.data.lines.map(l => l.qty)');
    c.ok(JSON.stringify(lines) === '[2,1]', 'scanning twice raised the quantity: ' + JSON.stringify(lines));
    // Quantities and costs typed in the table.
    await page.eval(`(() => {
      const rows = document.querySelectorAll('.editor tbody tr');
      const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input')); };
      set(rows[0].querySelector('input.qty'), '10'); set(rows[0].querySelector('input.money'), '30,00');
      set(rows[1].querySelector('input.qty'), '24'); set(rows[1].querySelector('input.money'), '1,10');
    })()`);
    c.ok((await page.eval('document.querySelector(".editor .doc-total").textContent')).includes('326,40'), 'total 10 × 30 + 24 × 1,10');
    await page.shot(shots + 'stage2-receipt-editor.png');
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    c.ok((await page.eval('document.querySelector("#toast").textContent')).includes('34 unidades'), 'toast names the units');
    c.ok((await page.eval('document.querySelector("#cardPane h1").textContent')).includes('E' + new Date().getFullYear() + '-0001'), 'numbered E<year>-0001');
    await page.shot(shots + 'stage2-receipt-card.png');
  });

  await c.step('an unknown code in a receipt creates the product on the spot', async () => {
    await page.key('F3');
    await page.waitFor('document.querySelector(".editor input.scan")');
    await page.eval(`(() => { const s = document.querySelector('.editor-head select'); s.value = String(CAT.suppliers[0].id); s.dispatchEvent(new Event('change')); })()`);
    await page.type('.editor input.scan', '4006381333931', { enter: true });
    await page.waitFor('document.querySelector(".modal")');
    await page.eval(`(() => {
      const inputs = document.querySelectorAll('.modal input');
      const set = (el, v) => { el.value = v; };
      set(inputs[0], 'Creatina Monohidrato'); set(inputs[1], '500 g'); set(inputs[3], '12,00'); set(inputs[4], '24,90');
    })()`);
    await page.click('.modal-foot .btn.primary');
    await page.waitFor('S.pane.data.lines.length === 1');
    await page.eval(`(() => { const q = document.querySelector('.editor tbody input.qty'); q.value = '6'; q.dispatchEvent(new Event('input')); })()`);
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    c.ok(await page.eval(product('Creatina Monohidrato · 500 g') + '.stock') === 6, 'new product has 6 in stock');
  });

  await c.step('a second receipt at another cost moves the average cost', async () => {
    const id = await page.eval(product('Whey Isolate · Chocolate 2 kg') + '.id');
    const sup = await page.eval('CAT.suppliers[0].id');
    await page.eval(`api('POST', '/api/documents', { kind: 'receipt', date: S.boot.today, supplier_id: ${sup}, lines: [{ product_id: ${id}, qty: 10, unit_cost_cents: 3600 }] }).then(() => reloadList('products'))`);
    const p = await page.eval(`(async () => (await api('GET', '/api/products/${id}')).product)()`);
    c.ok(p.avg_cost_cents === 3300 && p.cost_cents === 3600, 'avg 33,00 and last cost 36,00: ' + p.avg_cost_cents + ' / ' + p.cost_cents);
  });

  await c.step('an adjustment (merma) takes stock out at average cost', async () => {
    await page.click('#viewSwitch button', 'Documentos');
    await page.click('#newItem');
    await page.click('.choice', 'Ajuste de stock');
    await page.waitFor('document.querySelector(".editor input.scan")');
    await page.type('.editor input.scan', 'whey', {});
    await page.waitFor('document.querySelector(".picker-list:not([hidden]) .picker-row")');
    await page.key('Enter');
    await page.waitFor('S.pane.data.lines.length === 1');
    c.ok(await page.eval('document.querySelector(".editor tbody input.money").readOnly'), 'cost is the average (read-only)');
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    c.ok((await page.eval('document.querySelector(".doc-total").textContent')).includes('-33,00'), 'value −33,00');
    c.ok(await page.eval(product('Whey Isolate · Chocolate 2 kg') + '.stock') === 19, 'stock 19');
  });

  await c.step('a return to the supplier', async () => {
    await page.click('#newItem');
    await page.click('.choice', 'Devolución a proveedor');
    await page.waitFor('document.querySelector(".editor input.scan")');
    await page.eval(`(() => { const s = document.querySelector('.editor-head select'); s.value = String(CAT.suppliers[0].id); s.dispatchEvent(new Event('change')); })()`);
    await page.eval(`(() => { const i = document.querySelector('.editor-head .mini.grow input'); i.value = 'Bote roto'; i.dispatchEvent(new Event('input')); })()`);
    await page.type('.editor input.scan', '8400000000024', { enter: true });
    await page.eval(`(() => { const q = document.querySelector('.editor tbody input.qty'); q.value = '4'; q.dispatchEvent(new Event('input')); })()`);
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    c.ok((await page.eval('document.querySelector("#cardPane h1").textContent')).includes('DP'), 'numbered DP…');
    c.ok(await page.eval(product('Barrita Proteica · Cacahuete') + '.stock') === 20, 'bars 24 − 4 = 20');
  });

  await c.step('same-day edit of a receipt', async () => {
    await page.eval(`showDocument(S.lists.documents.items.find(d => d.display.endsWith('-0001') && d.kind === 'receipt').id)`);
    await page.waitFor('document.querySelector("#cardPane h1") && /Recepción E\\d{4}-0001/.test(document.querySelector("#cardPane h1").textContent)');
    await page.click('#cardPane .card-actions .btn', 'Editar');
    await page.waitFor('document.querySelector(".editor tbody input.qty")');
    await page.eval(`(() => { const q = document.querySelectorAll('.editor tbody input.qty')[1]; q.value = '30'; q.dispatchEvent(new Event('input')); })()`);
    await page.click('.editor .card-actions .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document"');
    c.ok(await page.eval(product('Barrita Proteica · Cacahuete') + '.stock') === 26, 'bars 30 − 4 = 26 after the edit');
  });

  await c.step('cancelling a receipt reverses it and keeps both in the list', async () => {
    const before = await page.eval(product('Creatina Monohidrato · 500 g') + '.stock');
    await page.eval(`showDocument(S.lists.documents.items.find(d => d.kind === 'receipt' && d.display.endsWith('-0002')).id)`);
    await page.waitFor('document.querySelector("#cardPane h1") && /Recepción E\\d{4}-0002/.test(document.querySelector("#cardPane h1").textContent)');
    await page.click('#cardPane .btn.danger');
    await page.waitFor('document.querySelector(".modal input")');
    await page.eval('document.querySelector(".modal input").value = "Albarán equivocado"');
    await page.click('.modal-foot .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document" && document.querySelector("#cardPane .badge.warn")');
    c.ok(await page.eval(product('Creatina Monohidrato · 500 g') + '.stock') === before - 6, 'stock back to ' + (before - 6));
    c.ok((await page.eval('document.querySelector("#cardPane .meta").textContent')).includes('Anula E'), 'reversal points to the original');
    await page.shot(shots + 'stage2-reversal.png');
  });

  await c.step('document list filters by kind and shows the cancelled one', async () => {
    const chips = await page.eval('Array.from(document.querySelectorAll("#chips .chip")).map(c => c.textContent)');
    c.ok(chips.includes('Recepciones4'), 'four receipts (one reversal): ' + chips.join(', '));
    await page.click('#chips .chip', 'Ajustes');
    c.ok(await page.eval('S.visible.length') === 1, 'one adjustment');
    await page.click('#chips .chip', 'Todos');
    await page.shot(shots + 'stage2-documents.png');
  });

  await c.step('product card shows the movements with the stock after each', async () => {
    await page.click('#viewSwitch button', 'Productos');
    await page.click('#list .row', 'Chocolate');
    await page.waitFor('document.querySelector(".moves-panel tbody tr")');
    const n = await page.eval('document.querySelectorAll(".moves-panel tbody tr").length');
    c.ok(n === 3, 'three movements: ' + n);
    c.ok((await page.eval('document.querySelector(".moves-panel tbody tr td:last-child").textContent')) === '19', 'stock after the newest is 19');
    c.ok((await page.eval('document.querySelector(".stock-big .v").textContent')) === '19', 'stock now 19');
    await page.shot(shots + 'stage2-product-moves.png');
  });

  await c.step('PDFs: receipt saved in documentos, valued stock list', async () => {
    const id = await page.eval(`S.lists.documents.items.find(d => d.kind === 'receipt').id`);
    const res = await page.eval(`api('POST', '/api/documents/${id}/print')`);
    const file = root + 'run/stand/data-demo/' + res.path.replace(/^data-demo[\\/]/, '').replace(/\\/g, '/');
    c.ok(existsSync(file), 'PDF kept at ' + res.path);
    const stock = await page.eval(`(async () => { const r = await fetch('/api/print/stock.pdf'); const b = new Uint8Array(await r.arrayBuffer()); return { s: r.status, head: String.fromCharCode(...b.slice(0, 5)) }; })()`);
    c.ok(stock.s === 200 && stock.head === '%PDF-', 'valued stock list');
    const kinds = readdirSync(root + 'run/stand/data-demo/documentos');
    c.ok(kinds.includes('receipt') && kinds.includes('inventario'), 'folders by kind: ' + kinds.join(', '));
  });

  await c.step('supplier card shows purchases', async () => {
    await page.click('#viewSwitch button', 'Proveedores');
    await page.click('#list .row', 'Nutri');
    await page.waitFor('document.querySelector(".two-panels .mini-bars")');
    c.ok((await page.eval('document.querySelector(".two-panels").textContent')).includes('E' + new Date().getFullYear()), 'receipts listed');
    await page.shot(shots + 'stage2-supplier.png');
  });

  c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
