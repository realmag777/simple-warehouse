// Stage 5 screen check: statistics, the cash of the day, report and data
// exports (CSV / PDF) and the product import from a file.
import { mkdirSync, writeFileSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();
const nb = (s) => s.split(String.fromCharCode(160)).join(' ');

try {
  await page.goto('http://127.0.0.1:8787/');
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelector("#list .list-empty, #list .row")');
  // Two months of history: receipts, sales by card and cash, a return.
  await page.eval(`(async () => {
    const cat = await api('POST', '/api/categories', { name: 'Proteína' });
    const acc = await api('POST', '/api/categories', { name: 'Accesorios' });
    const sup = await api('POST', '/api/suppliers', { name: 'Nutri Levante Distribuciones S.L.', active: true });
    const a = await api('POST', '/api/products', { name: 'Whey Isolate', variant: 'Chocolate 2 kg', ean: '8400000000017', category_id: cat.id, supplier_id: sup.id, cost_cents: 3000, price_cents: 4990, min_stock: 3, active: true });
    const g = await api('POST', '/api/products', { name: 'Guantes', variant: 'Talla M', category_id: acc.id, cost_cents: 800, price_cents: 1900, min_stock: 1, active: true });
    const prev = shiftDay(S.boot.today.slice(0, 8) + '01', -10);
    await api('POST', '/api/documents', { kind: 'receipt', date: prev, supplier_id: sup.id, lines: [{ product_id: a.id, qty: 10, unit_cost_cents: 3000 }, { product_id: g.id, qty: 5, unit_cost_cents: 800 }] });
    await api('POST', '/api/documents', { kind: 'sale', date: prev, payment: 'card', lines: [{ product_id: a.id, qty: 2 }] });
    await api('POST', '/api/documents', { kind: 'sale', date: S.boot.today, payment: 'cash', lines: [{ product_id: a.id, qty: 1 }, { product_id: g.id, qty: 2 }] });
    const s = await api('POST', '/api/documents', { kind: 'sale', date: S.boot.today, payment: 'card', lines: [{ product_id: g.id, qty: 1 }] });
    await api('POST', '/api/documents/' + s.id + '/cancel', { reason: 'Error' });
    await loadCatalog(); await reloadList(); await loadOverview();
  })()`);

  await c.step('Estadísticas opens in place of the card and agrees with the top bar', async () => {
    await page.click('#statsToggle');
    await page.waitFor('document.querySelector("#statsPane .stats .chart")');
    c.ok(await page.eval('document.querySelectorAll("#statsPane svg.chart")[0].querySelectorAll("rect").length') === 24, '12 months × 2 bars');
    const sales = nb(await page.eval('document.querySelector("#statsPane .month-box .v").textContent'));
    const top = nb(await page.eval('document.querySelectorAll("#figures .figure .value")[1].textContent'));
    c.ok(sales === top && sales === '87,90 €', 'sales this month ' + sales + ' = top bar ' + top);
    await page.waitFor('document.querySelector(".cash-expected b")');
    c.ok(nb(await page.eval('document.querySelector(".cash-expected b").textContent')) === '87,90 €', 'cash in the till');
    const best = await page.eval('Array.from(document.querySelectorAll("#statsPane .panel")).find(p => p.textContent.startsWith("Más vendidos")).querySelector("tbody tr").textContent');
    c.ok(best.startsWith('Guantes'), 'best seller by units this month: ' + best);
    await page.shot(shots + 'stage5-stats.png');
  });

  await c.step('reports download as CSV and PDF', async () => {
    const csv = await page.eval(`(async () => { const r = await fetch('/api/reports/monthly.csv'); const b = new Uint8Array(await r.arrayBuffer()); return { s: r.status, bom: b[0] === 0xEF && b[1] === 0xBB, text: new TextDecoder().decode(b) }; })()`);
    c.ok(csv.s === 200 && csv.bom && csv.text.includes('Mes;Ventas;Margen;Compras;Valor del stock'), 'monthly CSV with BOM and Spanish headers');
    const lines = csv.text.trim().split('\r\n');
    c.ok(lines.length === 13, '12 months + header: ' + lines.length);
    c.ok(lines[12].includes(';87,90;'), 'this month in the CSV: ' + lines[12]);
    for (const name of ['units', 'margin', 'category', 'payment', 'suppliers', 'cash']) {
      const pdf = await page.eval(`(async () => { const r = await fetch('/api/reports/${name}.pdf'); const b = new Uint8Array(await r.arrayBuffer()); return r.status + String.fromCharCode(...b.slice(0, 5)); })()`);
      c.ok(pdf === '200%PDF-', name + ' PDF');
    }
  });

  await c.step('data exports of Ajustes, Exportar', async () => {
    await page.click('#settingsBtn');
    await page.click('.set-nav button', 'Exportar');
    await page.waitFor('document.querySelectorAll(".export-line").length === 5');
    await page.shot(shots + 'stage5-export.png');
    await page.key('Escape');
    const files = await page.eval(`(async () => {
      const out = {};
      for (const f of ['productos.csv', 'proveedores.csv', 'documentos.csv?from=2000-01-01&to=' + S.boot.today, 'ventas-por-mes.csv', 'historial.csv?from=2000-01-01&to=' + S.boot.today]) {
        const r = await fetch('/api/export/' + f); const text = await r.text(); out[f.split('?')[0]] = { s: r.status, lines: text.trim().split('\\r\\n') };
      }
      return out;
    })()`);
    c.ok(files['productos.csv'].lines.length === 3 && files['productos.csv'].lines[0].includes('Cód. interno;Cód. barras;Nombre'), 'products CSV');
    c.ok(files['documentos.csv'].lines.length === 1 + 2 + 1 + 2 + 1 + 1, 'documents CSV: one row per line (' + files['documentos.csv'].lines.length + ')');
    c.ok(files['documentos.csv'].lines.some((l) => /\d\d\/\d\d\/\d{4}/.test(l)), 'dates dd/mm/yyyy');
    c.ok(files['ventas-por-mes.csv'].lines[0].includes(';ene;feb;'), 'months as columns');
    c.ok(files['historial.csv'].lines.length > 5 && files['proveedores.csv'].s === 200, 'audit and suppliers');
  });

  await c.step('a product list is imported from a file after a preview', async () => {
    const file = root + 'run/import-sample.csv';
    writeFileSync(file, '﻿Nombre;Sabor/Tamaño;Código de barras;Coste;PVP;Stock;Categoría;Proveedor\r\n' +
      'Creatina Monohidrato;500 g;4006381333931;12,00;24,90;8;Creatina;Deportes Mediterráneo S.L.\r\n' +
      'Whey Isolate;Chocolate 2 kg;8400000000017;30,00;52,90;6;;\r\n' +
      'Shaker;700 ml;;2,10;6,00;20;Accesorios;\r\n' +
      ';sin nombre;;1;2;3;;\r\n');
    await page.click('#settingsBtn');
    await page.click('.set-nav button', 'Importar');
    await page.waitFor('document.querySelector(".set-content input[type=file]")');
    const doc = await page.send('DOM.getDocument', { depth: -1 });
    const node = await page.send('DOM.querySelector', { nodeId: doc.root.nodeId, selector: '.set-content input[type=file]' });
    await page.send('DOM.setFileInputFiles', { files: [file.replace(/\//g, '\\')], nodeId: node.nodeId });
    await page.waitFor('document.querySelector(".import-result .month-box")');
    const box = await page.eval('Array.from(document.querySelectorAll(".import-result .month-box .v")).map(v => v.textContent).join("/")');
    c.ok(box === '2/1', 'two new, one updated: ' + box);
    c.ok((await page.eval('document.querySelector(".import-result").textContent')).includes('sin nombre'), 'the skipped row is explained');
    await page.shot(shots + 'stage5-import-preview.png');
    await page.click('.import-result .btn.primary');
    await page.waitFor('document.querySelector(".modal-back:last-child .modal-foot .btn.primary")');
    await page.eval('Array.from(document.querySelectorAll(".modal-foot .btn.primary")).pop().click()');
    await page.waitFor('document.querySelector(".import-result").textContent.includes("Importados")');
    await page.key('Escape');
    await sleep(400);
    const state = await page.eval(`S.lists.products.items.map(p => p.name + ':' + p.stock + ':' + p.price_cents).sort().join(',')`);
    c.ok(state === 'Creatina Monohidrato:8:2490,Guantes:3:1900,Shaker:20:600,Whey Isolate:6:5290', 'products after import: ' + state);
    c.ok(await page.eval('CAT.suppliers.some(s => s.name.startsWith("Deportes"))'), 'supplier created');
  });

  c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
