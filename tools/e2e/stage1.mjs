// Stage 1 screen check: categories, a supplier and products made through the
// screens; list, chips, search, scanner, photo, history, duplicate, print.
import { mkdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const shots = new URL('../../run/shots/', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();

// Set form fields by their data-k key and fire the events the card listens to.
async function fill(values) {
  await page.eval(`(() => {
    const values = ${JSON.stringify(values)};
    for (const [k, v] of Object.entries(values)) {
      const el = document.querySelector('#cardPane [data-k="' + k + '"]');
      if (!el) throw new Error('no field ' + k);
      if (el.type === 'checkbox') el.checked = v; else el.value = v;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
    }
  })()`);
}

try {
  await page.open('http://127.0.0.1:8787/');
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelector("#list .list-empty, #list .row")');

  await c.step('categories are added in Ajustes', async () => {
    await page.click('#settingsBtn');
    await page.click('.set-nav button', 'Categorías');
    for (const name of ['Proteína', 'Creatina', 'Accesorios']) {
      await page.waitFor('document.querySelector(".set-content input[placeholder]")');
      await page.eval(`(() => { const i = document.querySelector('.set-content .set-line:last-child input'); i.value = ${JSON.stringify(name)}; })()`);
      await page.click('.set-content .set-line:last-child button');
      await page.waitFor(`document.querySelector(".set-content").textContent.includes(${JSON.stringify(name)}) || Array.from(document.querySelectorAll(".set-content input")).some(i => i.value === ${JSON.stringify(name)})`);
    }
    await page.shot(shots + 'stage1-categories.png');
    await page.key('Escape');
  });

  await c.step('a supplier is created from its card', async () => {
    await page.click('#viewSwitch button', 'Proveedores');
    await page.click('#newItem');
    await page.waitFor('document.querySelector("#cardPane [data-k=name]")');
    await fill({ name: 'Nutri Levante Distribuciones S.L.', nif: 'b00000000', contact: 'Ana', phone: '600 000 001', email: 'pedidos@example.com', payment_terms: 'Transferencia 30 días' });
    c.ok(!(await page.eval('document.querySelector("#cardDirty").hidden')), 'dirty badge shows unsaved changes');
    await page.click('#cardPane .btn.primary');
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Nutri Levante")');
    c.ok((await page.eval('document.querySelector("#list").textContent')).includes('Nutri Levante'), 'supplier in the list');
    c.ok((await page.eval('document.querySelector("#cardPane .meta").textContent')).includes('B00000000'), 'NIF in capitals');
  });

  await c.step('a product is created with category, supplier, prices and barcode', async () => {
    await page.click('#viewSwitch button', 'Productos');
    await page.click('#newItem');
    await page.waitFor('document.querySelector("#cardPane [data-k=name]")');
    const ids = await page.eval(`({ cat: CAT.categories.find(x => x.name === 'Proteína').id, sup: CAT.suppliers[0].id })`);
    await fill({ name: 'Whey Isolate', brand: 'Marca A', variant: 'Chocolate 2 kg', category_id: String(ids.cat), supplier_id: String(ids.sup), ean: '8400000000017', cost_cents: '30', price_cents: '49,90', min_stock: '3', location: 'Vitrina 2' });
    c.ok((await page.eval('document.querySelector("#marginBox").value')) === '19,90 € · 39,9 %', 'margin € and % from cost and PVP');
    await page.click('#cardPane .btn.primary');
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Whey Isolate")');
    c.ok((await page.eval('document.querySelector("#cardPane .meta").textContent')).includes('P0000'), 'internal code generated');
    await page.shot(shots + 'stage1-product.png');
  });

  await c.step('a wrong barcode is refused and the field marked', async () => {
    await page.click('#newItem');
    await page.waitFor('document.querySelector("#cardPane [data-k=name]") && document.querySelector("#cardPane h1").textContent.includes("nuevo")');
    await fill({ name: 'Creatina Monohidrato', ean: '8400000000018', price_cents: '24,90', cost_cents: '12' });
    await page.click('#cardPane .btn.primary');
    await page.waitFor('document.querySelector("#toast.error")');
    c.ok((await page.eval('document.querySelector("#toast").textContent')).includes('código de barras'), 'error names the barcode');
    c.ok(await page.eval('document.querySelector("[data-k=ean]").classList.contains("invalid")'), 'barcode field marked');
    await fill({ ean: '' });
    await page.click('#cardPane .btn.primary');
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Creatina")');
  });

  await c.step('duplicate makes another flavour without codes', async () => {
    await page.click('#list .row', 'Whey Isolate');
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Whey Isolate")');
    await page.click('#cardPane .card-actions .btn', 'Duplicar');
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("(copia)")');
    await fill({ variant: 'Vainilla 2 kg' });
    await page.click('#cardPane .btn.primary');
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Vainilla")');
    c.ok(await page.eval('S.lists.products.items.length') === 3, 'three products');
  });

  await c.step('leaving a changed card asks first', async () => {
    await fill({ location: 'Vitrina 9' });
    await page.click('#list .row', 'Creatina');
    await page.waitFor('document.querySelector(".modal")');
    c.ok((await page.eval('document.querySelector(".modal").textContent')).includes('sin guardar'), 'unsaved-changes question');
    await page.click('.modal-foot .btn', 'Guardar');
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Creatina")');
  });

  await c.step('search by name, barcode and supplier; chips count', async () => {
    await page.type('#search', 'whey choco');
    c.ok(await page.eval('S.visible.length') === 1, 'name tokens in any order');
    await page.eval('document.querySelector("#search").value = ""; document.querySelector("#search").dispatchEvent(new Event("input"))');
    await page.eval('document.querySelector("#searchBy").value = "supplier"; document.querySelector("#searchBy").dispatchEvent(new Event("change"))');
    await page.type('#search', 'levante');
    c.ok(await page.eval('S.visible.length') === 2, 'two products of the supplier');
    await page.eval('document.querySelector("#search").value = ""; document.querySelector("#search").dispatchEvent(new Event("input"))');
    await page.eval('document.querySelector("#searchBy").value = "name"; document.querySelector("#searchBy").dispatchEvent(new Event("change"))');
    const chips = await page.eval('Array.from(document.querySelectorAll("#chips .chip")).map(c => c.textContent)');
    c.ok(chips.includes('Activos3') && chips.includes('Sin stock3'), 'chips: ' + chips.join(', '));
  });

  await c.step('a scanned barcode opens its product', async () => {
    await page.click('#list .row', 'Creatina');
    await page.type('#search', '8400000000017', { enter: true });
    await page.waitFor('document.querySelector("#cardPane h1").textContent.includes("Chocolate")');
    c.ok(await page.eval('document.querySelector("#search").value') === '', 'search box cleared for the next scan');
    await page.type('#search', '4006381333931', { enter: true });
    await page.waitFor('document.querySelector(".modal")');
    c.ok((await page.eval('document.querySelector(".modal").textContent')).includes('4006381333931'), 'unknown code offers a new product');
    await page.click('.modal-foot .btn.primary');
    await page.waitFor('document.querySelector("#cardPane [data-k=ean]") && document.querySelector("#cardPane [data-k=ean]").value === "4006381333931"');
    await page.click('#list .row', 'Creatina');
    await sleep(300);
  });

  await c.step('photo upload shows in the list and the card', async () => {
    const id = await page.eval('S.lists.products.items.find(p => p.variant === "Chocolate 2 kg").id');
    await page.eval(`(async () => {
      const canvas = document.createElement('canvas'); canvas.width = 900; canvas.height = 600;
      const g = canvas.getContext('2d'); g.fillStyle = '#7b3f00'; g.fillRect(0, 0, 900, 600); g.fillStyle = '#fff'; g.font = '120px sans-serif'; g.fillText('WHEY', 200, 340);
      const blob = await new Promise(r => canvas.toBlob(r, 'image/png'));
      await api('POST', '/api/products/${id}/photo', undefined, blob);
      await reloadList('products'); showPane({ kind: 'product', view: 'products', id: ${id} });
    })()`);
    await page.waitFor('document.querySelector("#photoBtn").style.backgroundImage.includes("photo")');
    c.ok(await page.eval('document.querySelectorAll("#list .avatar img").length') === 1, 'list shows the photo');
  });

  await c.step('history of changes lists the price change', async () => {
    await fill({ price_cents: '52,90' });
    await page.click('#cardPane .btn.primary');
    await page.waitFor('document.querySelector("#toast.ok")');
    await page.click('#cardPane .card-actions .btn', 'Historial');
    await page.waitFor('document.querySelector(".modal .tbl")');
    const text = await page.eval('document.querySelector(".modal").textContent');
    c.ok(text.includes('PVP: 49,90') && text.includes('52,90'), 'audit shows PVP before → after');
    await page.shot(shots + 'stage1-history.png');
    await page.key('Escape');
  });

  await c.step('the list prints as a PDF', async () => {
    const res = await page.eval(`(async () => {
      const r = await fetch('/api/print/list.pdf', { method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ view: 'products', title: 'Activos', ids: S.visible.map(x => x.id) }) });
      const b = new Uint8Array(await r.arrayBuffer());
      return { status: r.status, type: r.headers.get('content-type'), head: String.fromCharCode(...b.slice(0, 8)), size: b.length };
    })()`);
    c.ok(res.status === 200 && res.type === 'application/pdf' && res.head === '%PDF-1.4', 'PDF answer ' + JSON.stringify(res));
  });

  await c.step('supplier card lists its products', async () => {
    await page.click('#viewSwitch button', 'Proveedores');
    await page.click('#list .row', 'Nutri');
    await page.waitFor('document.querySelector(".two-panels")');
    c.ok((await page.eval('document.querySelector(".two-panels").textContent')).includes('Productos (2)'), 'two products of the supplier');
    await page.shot(shots + 'stage1-supplier.png');
  });

  await c.step('Ajustes tabs Empresa, Ventas, Stock open and save', async () => {
    await page.click('#settingsBtn');
    await page.click('.set-nav button', 'Empresa');
    await page.waitFor('document.querySelectorAll(".set-content input").length === 5');
    await page.eval('document.querySelector(".set-content input").value = "Sparta Club"');
    await page.click('.set-content .btn.primary');
    await page.waitFor('document.querySelector("#toast.ok")');
    await page.click('.set-nav button', 'Ventas');
    await page.waitFor('document.querySelector(".method-toggles")');
    await page.click('.set-nav button', 'Stock');
    await page.waitFor('document.querySelector(".set-content select")');
    await page.shot(shots + 'stage1-settings-stock.png');
    await page.key('Escape');
  });

  c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
