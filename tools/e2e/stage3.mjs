// Stage 3 screen check: the counter. F2, scanning, quantities, a changed
// price, discounts, payment methods, Enter never charges, F9 charges, the
// stock warning, the top bar figures, returns and the sales note PDF.
import { mkdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();
const product = (name) => `S.lists.products.items.find(p => p.name + (p.variant ? ' · ' + p.variant : '') === ${JSON.stringify(name)})`;
const figure = (label) => page.eval(`Array.from(document.querySelectorAll('#figures .figure')).find(f => f.textContent.startsWith(${JSON.stringify(label)})).querySelector('.value').textContent.split(String.fromCharCode(160)).join(' ')`);

try {
  await page.goto('http://127.0.0.1:8787/');
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelector("#list .list-empty, #list .row")');
  await page.eval(`(async () => {
    const sup = await api('POST', '/api/suppliers', { name: 'Nutri Levante Distribuciones S.L.', active: true });
    const a = await api('POST', '/api/products', { name: 'Whey Isolate', variant: 'Chocolate 2 kg', ean: '8400000000017', supplier_id: sup.id, cost_cents: 3000, price_cents: 4990, min_stock: 3, active: true });
    const b = await api('POST', '/api/products', { name: 'Barrita Proteica', variant: 'Cacahuete', ean: '8400000000024', supplier_id: sup.id, cost_cents: 110, price_cents: 250, min_stock: 12, active: true });
    const g = await api('POST', '/api/products', { name: 'Guantes', variant: 'Talla M', ean: '8400000000031', cost_cents: 800, price_cents: 1900, min_stock: 1, active: true });
    await api('POST', '/api/documents', { kind: 'receipt', date: S.boot.today, supplier_id: sup.id, lines: [
      { product_id: a.id, qty: 10, unit_cost_cents: 3000 }, { product_id: b.id, qty: 24, unit_cost_cents: 110 }, { product_id: g.id, qty: 1, unit_cost_cents: 800 } ] });
    await loadCatalog(); await reloadList(); await loadOverview();
  })()`);

  await c.step('top bar shows the five figures', async () => {
    const labels = await page.eval('Array.from(document.querySelectorAll("#figures .label")).map(l => l.textContent)');
    c.ok(labels.join('|') === 'Ventas hoy|Ventas este mes|Margen este mes|Valor del stock|Stock bajo', labels.join('|'));
    c.ok((await figure('Valor del stock')) === '334,40 €', 'stock value 300 + 26,40 + 8: ' + await figure('Valor del stock'));
    c.ok((await figure('Stock bajo')) === '1', 'gloves at minimum count as low');
  });

  await c.step('F2 opens the counter; scanning adds and raises lines; Enter never charges', async () => {
    await page.key('F2');
    await page.waitFor('document.querySelector(".sale input.scan")');
    await page.type('.sale input.scan', '8400000000017', { enter: true });
    await page.type('.sale input.scan', '8400000000024', { enter: true });
    await page.type('.sale input.scan', '8400000000024', { enter: true });
    await page.key('Enter');
    await sleep(300);
    c.ok(await page.eval('S.pane.kind === "sale" && S.pane.sale.lines.length === 2 && !S.pane.last'), 'still two lines, nothing charged');
    c.ok(await page.eval('S.pane.sale.lines[1].qty') === 2, 'second scan raised the quantity');
    c.ok(await page.eval('document.activeElement && document.activeElement.classList.contains("scan")'), 'focus stays on the scan field');
  });

  await c.step('a changed price, a line discount and a total discount', async () => {
    await page.eval(`(() => { const p = document.querySelectorAll('.sale tbody tr')[0].querySelectorAll('input.money')[0]; p.value = '45,00'; p.dispatchEvent(new Event('change')); })()`);
    await page.waitFor('document.querySelector(".sale input.money.changed")');
    await page.eval(`(() => { const d = document.querySelectorAll('.sale tbody tr')[1].querySelectorAll('input.money')[1]; d.value = '0,50'; d.dispatchEvent(new Event('change')); })()`);
    await sleep(200);
    await page.eval(`(() => { const d = document.querySelector('.sale-extra input.money'); d.value = '1'; d.dispatchEvent(new Event('change')); })()`);
    await sleep(200);
    // 45,00 + 2 × 2,50 − 0,50 − 1,00 = 48,50
    c.ok((await page.eval('document.querySelector(".sale-total .v").textContent.split(String.fromCharCode(160)).join(" ")')) === '48,50 €', 'total ' + await page.eval('document.querySelector(".sale-total .v").textContent.split(String.fromCharCode(160)).join(" ")'));
    await page.click('.pay-btn', 'Bizum');
    c.ok(await page.eval('S.pane.sale.payment') === 'bizum', 'Bizum chosen');
    await page.shot(shots + 'stage3-sale.png');
  });

  await c.step('F9 charges and the screen is ready for the next sale', async () => {
    await page.key('F9');
    await page.waitFor('document.querySelector(".last-sale")');
    c.ok((await page.eval('document.querySelector(".last-sale").textContent')).includes('48,50'), 'last sale shown');
    c.ok(await page.eval('S.pane.sale.lines.length') === 0, 'empty for the next customer');
    c.ok((await figure('Ventas hoy')) === '48,50 €', 'sales today');
    // Margin: 48,50 − (30,00 + 2 × 1,10) = 16,30
    c.ok((await figure('Margen este mes')) === '16,30 €', 'margin this month ' + await figure('Margen este mes'));
    c.ok(await page.eval(product('Barrita Proteica · Cacahuete') + '.stock') === 22, 'bars 24 − 2');
  });

  await c.step('selling beyond stock is allowed with a visible warning', async () => {
    await page.type('.sale input.scan', '8400000000031', { enter: true });
    await page.type('.sale input.scan', '8400000000031', { enter: true });
    await page.waitFor('document.querySelector(".short-warn")');
    c.ok((await page.eval('document.querySelector(".short-stock").textContent')).includes('quedan 1'), 'line says only 1 left');
    await page.click('.pay-btn', 'Efectivo');
    await page.eval(`(() => { const g = document.querySelectorAll('.sale-extra input.money')[1]; g.value = '50'; g.dispatchEvent(new Event('input')); })()`);
    c.ok((await page.eval('document.querySelector(".change").textContent.split(String.fromCharCode(160)).join(" ")')) === 'Cambio 12,00 €', 'change for cash');
    await page.shot(shots + 'stage3-short.png');
    await page.click('.btn.charge');
    await page.waitFor('S.pane.last && S.pane.last.total_cents === 3800');
    await sleep(1800);
    c.ok((await page.eval('document.querySelector("#toast").textContent')).includes('sin stock suficiente'), 'warning after charging');
    c.ok(await page.eval(product('Guantes · Talla M') + '.stock') === -1, 'stock −1 until a count fixes it');
  });

  await c.step('the sales note prints as a PDF', async () => {
    const id = await page.eval('S.pane.last.id');
    const res = await page.eval(`(async () => { const r = await fetch('/api/documents/${id}/pdf'); const b = new Uint8Array(await r.arrayBuffer()); return { s: r.status, head: String.fromCharCode(...b.slice(0, 5)) }; })()`);
    c.ok(res.s === 200 && res.head === '%PDF-', 'nota de venta PDF');
  });

  await c.step('a partial return, then the rest', async () => {
    const saleId = await page.eval(`S.lists.documents.items.find(d => d.kind === 'sale' && d.total_cents === 4850).id`);
    await page.eval(`showDocument(${saleId})`);
    await page.waitFor('document.querySelector("#cardPane h1") && document.querySelector("#cardPane h1").textContent.startsWith("Venta V")');
    await page.click('#cardPane .btn.danger', 'Devolución');
    await page.waitFor('document.querySelectorAll(".modal tbody input.qty").length === 2');
    await page.eval(`(() => { const q = document.querySelectorAll('.modal tbody input.qty'); q[0].value = '0'; q[1].value = '1'; document.querySelector('.modal input.grow').value = 'Caducada'; })()`);
    await page.click('.modal-foot .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document" && document.querySelector("#cardPane h1").textContent.startsWith("Devolución")');
    // 2,50 − half of 0,50 − its share of the 1,00 total discount
    const total = await page.eval('document.querySelector(".doc-total b").textContent.split(String.fromCharCode(160)).join(" ")');
    c.ok(/Total -2,\d\d €/.test(total), 'partial return total ' + total);
    c.ok((await page.eval('document.querySelector("#cardPane .meta").textContent')).includes('Devolución de V'), 'links to the sale');
    await page.eval(`showDocument(${saleId})`);
    await page.waitFor('document.querySelector("#cardPane h1").textContent.startsWith("Venta V") && document.querySelector("#cardPane .badge.blocked")');
    await page.click('#cardPane .btn.danger', 'Devolución');
    await page.waitFor('document.querySelectorAll(".modal tbody input.qty").length === 2');
    c.ok(await page.eval('document.querySelectorAll(".modal tbody input.qty")[1].value') === '1', 'one bar left to return');
    await page.eval(`document.querySelector('.modal input.grow').value = 'Cambio de opinión'`);
    await page.click('.modal-foot .btn.primary');
    await page.waitFor('S.pane && S.pane.kind === "document" && document.querySelector("#cardPane h1").textContent.startsWith("Devolución")');
    await page.shot(shots + 'stage3-return.png');
    c.ok(await page.eval(product('Barrita Proteica · Cacahuete') + '.stock') === 24, 'bars back to 24');
    c.ok(await page.eval(product('Whey Isolate · Chocolate 2 kg') + '.stock') === 10, 'whey back to 10');
    c.ok((await figure('Ventas hoy')) === '38,00 €', 'only the gloves sale is left: ' + await figure('Ventas hoy'));
  });

  await c.step('the figure "Stock bajo" opens its chip with the same count', async () => {
    await page.click('#figures .figure', 'Stock bajo');
    c.ok(await page.eval('S.view === "products" && S.lists.products.filter === "low"'), 'chip Stock bajo');
    c.ok(String(await page.eval('S.visible.length')) === await figure('Stock bajo'), 'list and figure agree');
  });

  c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
