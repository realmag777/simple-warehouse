// Stage 8 screen check on the seeded demo (`stand.ps1 start -Seed 120`):
// simple mode (start screen, fewer figures, filters and columns) and
// "Personal", what the people of the gym take, with a folder per person.
import { mkdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();
const nb = (s) => s.split(String.fromCharCode(160)).join(' ');
const visible = (sel) => `(() => { const el = document.querySelector(${JSON.stringify(sel)}); return Boolean(el && el.offsetParent); })()`;
const product = (ean) => `S.lists.products.items.find((p) => p.ean === ${JSON.stringify(ean)})`;
const WATER = '8400001000955'; // Agua Mineral · 500 ml
const BAR = '8400001000375'; // Barrita Proteica · Cacahuete

async function addPerson(name) {
  await page.click('.card.staff .card-actions .btn');
  await page.waitFor('document.querySelector(".modal input")');
  await page.eval(`document.querySelector('.modal input').value = ${JSON.stringify(name)}`);
  await page.click('.modal-foot .btn.primary');
  await sleep(400);
}
async function folder() {
  return page.eval(`Array.from(document.querySelectorAll('.staff-folder tbody tr')).map((r) => r.children[1].textContent + ' x' + r.children[2].textContent)`);
}

try {
  await page.open('http://127.0.0.1:8787/', { simple: true });
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelectorAll("#list .row").length > 5');

  await c.step('simple mode: start screen, two figures, fewer buttons and filters', async () => {
    c.ok(await page.eval('S.simple === true && document.body.classList.contains("simple")'), 'simple mode on by default');
    c.ok(await page.eval('document.querySelectorAll(".home-tile").length') === 3, 'three big buttons');
    const labels = await page.eval('Array.from(document.querySelectorAll("#figures .label")).map((l) => l.textContent).join("|")');
    c.ok(labels === 'Ventas hoy|Stock bajo', 'figures: ' + labels);
    c.ok(!(await page.eval(visible('#orderBtn'))) && !(await page.eval(visible('#statsToggle'))), 'Pedir and Estadísticas hidden');
    c.ok(await page.eval(visible('#staffBtn')), 'Personal on the top bar');
    const chips = await page.eval('Array.from(document.querySelectorAll("#chips .chip")).length');
    c.ok(chips === 5, 'five product filters: ' + chips);
    await page.shot(shots + 'stage8-home.png');
  });

  await c.step('Personal: add people, a duplicate name is refused', async () => {
    await page.click('.home-tile.staff');
    await page.waitFor('document.querySelector(".card.staff")');
    c.ok((await page.eval('document.querySelector(".staff-people").textContent')).includes('Todavía no hay nadie'), 'empty list explained');
    await addPerson('Javi');
    await page.waitFor('document.querySelector(".staff-take input.scan")');
    await addPerson('Hijo');
    await addPerson('javi');
    c.ok((await page.eval('document.querySelector("#toast").textContent')).includes('Ya hay una persona'), 'duplicate refused');
    await page.key('Escape');
    c.ok(await page.eval('document.querySelectorAll(".person").length') === 2, 'two people');
  });

  const salesBefore = await page.eval('S.overview.figures.sales_today_cents');
  const waterBefore = await page.eval(product(WATER) + '.stock');
  const barBefore = await page.eval(product(BAR) + '.stock');

  await c.step('Javi takes two waters (scanner) and a bar (by name)', async () => {
    await page.click('.person', 'Javi');
    await page.waitFor('document.querySelector(".person.on") && document.querySelector(".person.on").textContent.includes("Javi") && document.querySelector(".staff-take input.scan")');
    await page.type('.staff-take input.scan', WATER, { enter: true });
    await page.type('.staff-take input.scan', WATER, { enter: true });
    await page.type('.staff-take input.scan', 'proteica cacahuete');
    await page.waitFor('document.querySelector(".picker-list:not([hidden]) .picker-row")');
    await page.key('Enter');
    await sleep(300);
    c.ok(await page.eval('JSON.stringify(S.pane.lines.map((l) => l.qty))') === '[2,1]', 'lines 2 + 1');
    await page.shot(shots + 'stage8-staff-take.png');
    await page.click('.staff-take .btn.record');
    await page.waitFor('document.querySelectorAll(".staff-folder tbody tr").length === 2');
    c.ok((await page.eval('document.querySelector("#toast").textContent')).includes('Apuntado a Javi: 3 uds.'), 'toast');
    const total = nb(await page.eval('document.querySelector(".staff-folder .doc-total b").textContent'));
    c.ok(total === '3 uds. · 8,20 €', 'folder total ' + total);
    const month = await page.eval('document.querySelector(".month-switch .month").textContent');
    c.ok(/^[A-Z][a-z]+ \d{4}$/.test(month), 'month name: ' + month);
    c.ok(await page.eval(product(WATER) + '.stock') === waterBefore - 2, 'water stock down by 2');
    c.ok(await page.eval(product(BAR) + '.stock') === barBefore - 1, 'bar stock down by 1');
    c.ok(await page.eval('S.overview.figures.sales_today_cents') === salesBefore, 'sales today untouched');
    await page.shot(shots + 'stage8-staff-folder.png');
  });

  await c.step('each person has their own folder', async () => {
    await page.click('.person', 'Hijo');
    await page.waitFor('document.querySelector(".person.on").textContent.includes("Hijo") && document.querySelector(".staff-take input.scan")');
    await page.type('.staff-take input.scan', BAR, { enter: true });
    await page.click('.staff-take .btn.record');
    await page.waitFor('document.querySelectorAll(".staff-folder tbody tr").length === 1');
    c.ok(JSON.stringify(await folder()) === JSON.stringify(['Barrita Proteica · Cacahuete x1']), 'Hijo: one bar');
    const javi = await page.eval(`Array.from(document.querySelectorAll('.person')).find((p) => p.textContent.includes('Javi')).textContent`);
    c.ok(nb(javi).includes('3 uds. · 8,20 €'), 'Javi still 3: ' + javi);
  });

  await c.step('the documents list names the person; a cancelled record leaves the folder', async () => {
    await reload();
    const row = await page.eval(`(() => { const d = S.lists.documents.items.find((x) => x.kind === 'adjustment' && x.party === 'Javi'); return d && { id: d.id }; })()`);
    c.ok(row, 'adjustment in Javi\'s name');
    await page.eval(`showDocument(${row.id})`);
    await page.waitFor('document.querySelector("#cardPane .meta") && document.querySelector("#cardPane .meta").textContent.includes("Consumo de Javi")');
    c.ok(true, 'card says "Consumo de Javi"');
    await page.eval(`api('POST', '/api/documents/${row.id}/cancel', { reason: 'Error' })`);
    await page.eval('openStaff()');
    await page.waitFor('document.querySelector(".card.staff .person")');
    await page.click('.person', 'Javi');
    await page.waitFor('document.querySelector(".person.on") && document.querySelector(".person.on").textContent.includes("Javi") && document.querySelector(".staff-folder")');
    await sleep(300);
    await page.eval('reloadList("products")');
    c.ok((await page.eval('document.querySelector(".staff-folder").textContent')).includes('Nada en este mes'), 'folder empty after the cancellation');
    c.ok(await page.eval(product(WATER) + '.stock') === waterBefore, 'water back');
  });

  await c.step('a person taken off the list keeps their records and cannot record', async () => {
    await page.click('.person', 'Hijo');
    await page.waitFor('document.querySelector(".person.on").textContent.includes("Hijo")');
    await page.click('.folder-actions .btn', 'Quitar de la lista');
    await page.waitFor('document.querySelector(".modal")');
    await page.click('.modal-foot .btn.primary');
    await page.waitFor('document.querySelector(".person.dim")');
    c.ok(await page.eval('document.querySelectorAll(".person-grid .person").length') === 2, 'still shown (dim) while selected');
    c.ok(!(await page.eval('Boolean(document.querySelector(".staff-take"))')), 'no scan field for someone off the list');
    await page.click('.person', 'Javi');
    await page.waitFor('document.querySelector(".person.on").textContent.includes("Javi")');
    c.ok(await page.eval('document.querySelectorAll(".person-grid .person").length') === 1, 'off the grid');
    c.ok((await page.eval('document.querySelector(".staff-inactive").textContent')).includes('Hijo'), 'listed as off the list');
    const hijo = await page.eval(`S.pane.people.find((p) => p.name === 'Hijo').id`);
    const refused = await page.eval(`(async () => { try { await api('POST', '/api/documents', { kind: 'adjustment', reason: 'consumo', person_id: ${hijo}, date: S.boot.today, lines: [{ product_id: ${await page.eval(product(BAR) + '.id')}, qty: -1 }] }); return 'saved'; } catch (e) { return e.message; } })()`);
    c.ok(/no está en la lista|person_unknown/.test(refused), 'refused: ' + refused);
  });

  await c.step('simple editors: no lot code on receipts, no discount or customer on sales', async () => {
    await page.key('F3');
    await page.waitFor('document.querySelector(".editor input.scan")');
    await page.eval(`(() => { const s = document.querySelector('.editor-head select'); s.value = String(CAT.suppliers[0].id); s.dispatchEvent(new Event('change')); })()`);
    await page.type('.editor input.scan', BAR, { enter: true });
    await page.waitFor('document.querySelector(".editor tbody tr")');
    c.ok(!(await page.eval(visible('.editor tbody input.lot'))), 'lot hidden');
    c.ok(await page.eval(visible('.editor tbody input[type=date]')), 'expiry kept');
    await page.click('.editor .card-actions .btn', 'Descartar');
    await sleep(300);
    if (await page.eval('Boolean(document.querySelector(".modal"))')) await page.click('.modal-foot .btn.primary');
    await page.key('F2');
    await page.waitFor('document.querySelector(".sale input.scan")');
    await page.type('.sale input.scan', BAR, { enter: true });
    await page.waitFor('document.querySelector(".sale tbody tr")');
    c.ok(await page.eval('Array.from(document.querySelectorAll(".sale thead th")).filter((th) => th.offsetParent).length') === 5, 'no discount column');
    c.ok(!(await page.eval(`Array.from(document.querySelectorAll('.sale-extra label')).some((l) => l.offsetParent && l.textContent.includes('Cliente'))`)), 'no customer field');
    c.ok((await page.eval('document.querySelector(".sale-total .k").textContent')) === 'Total · 1 ud.', 'singular "1 ud."');
    await page.shot(shots + 'stage8-sale-simple.png');
    await page.click('.sale .card-actions .btn', 'Vaciar');
    await sleep(300);
    if (await page.eval('Boolean(document.querySelector(".modal"))')) await page.click('.modal-foot .btn.primary');
  });

  await c.step('Ajustes switches to the complete mode', async () => {
    await page.click('#settingsBtn');
    await page.waitFor('document.querySelector(".set-content input[type=checkbox]")');
    await page.eval(`(() => { const box = Array.from(document.querySelectorAll('.set-content label.check')).find((l) => l.textContent.includes('Modo sencillo')).querySelector('input'); box.checked = false; box.dispatchEvent(new Event('change')); })()`);
    await sleep(1500);
    await page.waitFor('typeof S !== "undefined" && S.boot && S.boot.simple === false && document.querySelectorAll("#figures .figure").length === 5');
    c.ok(await page.eval(visible('#orderBtn')) && await page.eval(visible('#statsToggle')), 'Pedir and Estadísticas back');
    c.ok(await page.eval('document.querySelectorAll("#chips .chip").length') === 7, 'all product filters');
  });

  c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);

async function reload() {
  await page.click('#viewSwitch button', 'Documentos');
  await page.eval('reloadList("documents")');
  await sleep(400);
}
