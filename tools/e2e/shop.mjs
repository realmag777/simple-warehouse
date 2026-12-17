// Screen check of the simple catalogue on the demo shop
// (`stand.ps1 start -Seed 1`): tiles, search, sell, own use, undo, a new
// product with a photo and a new supplier, a changed stock, removing a product.
import { mkdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();
const nb = (s) => s.split(String.fromCharCode(160)).join(' ');
const tile = (name) => `Array.from(document.querySelectorAll('.tile')).find((t) => t.querySelector('.tile-name').textContent === ${JSON.stringify(name)})`;
const stockOf = (name) => page.eval(`S.products.find((p) => p.name === ${JSON.stringify(name)}).stock`);
const today = () => page.eval('S.today.sales_cents');
const WATER = 'Agua mineral 500 ml';
const BAR = 'Barrita proteica cacahuete';

async function openTile(name) {
  await page.eval(`${tile(name)}.click()`);
  await page.waitFor('document.querySelector(".card")');
}

try {
  await page.goto('http://127.0.0.1:8787/');
  await page.waitFor('document.querySelectorAll(".tile").length > 5');

  await c.step('the catalogue: tiles with a picture, price and stock', async () => {
    c.ok(await page.eval('document.querySelectorAll(".tile").length') === 28, 'all 28 demo products');
    c.ok(await page.eval('Array.from(document.querySelectorAll(".tile .pic")).every((p) => p.offsetHeight > 150)'), 'square pictures');
    await page.waitFor('Array.from(document.querySelectorAll(".tile img")).length === 28 && Array.from(document.querySelectorAll(".tile img")).every((i) => i.complete && i.naturalWidth > 0)', 15000);
    c.ok(true, 'every demo product shows its photo');
    c.ok(await page.eval(`${tile('Creatina monohidrato 500 g')}.querySelector('.stock').textContent`) === 'Agotado', 'out of stock shown');
    c.ok(nb(await page.eval('document.querySelector("#todaySales").textContent')).startsWith('Hoy '), 'today\'s sales on top');
    c.ok(await page.eval('Boolean(document.querySelector("#addBtn")) && document.querySelector("#addBtn").offsetParent !== null'), 'green + on top');
    c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll, the catalogue scrolls');
    await page.shot(shots + 'shop-catalog.png');
  });

  await c.step('search by name; Enter opens a single result', async () => {
    await page.type('#search', 'whey');
    c.ok(await page.eval('document.querySelectorAll(".tile").length') === 3, 'three whey');
    await page.eval(`(() => { const s = document.querySelector('#search'); s.value = 'isolate fresa'; s.dispatchEvent(new Event('input')); })()`);
    await page.key('Enter');
    await page.waitFor('document.querySelector(".card")');
    c.ok((await page.eval('document.querySelector(".card-name").textContent')) === 'Whey isolate fresa 1 kg', 'card opened');
    await page.key('Escape');
    await page.key('Escape');
    c.ok(await page.eval('document.querySelectorAll(".tile").length') === 28, 'Escape clears the search');
  });

  await c.step('sell two waters, then undo', async () => {
    const before = await stockOf(WATER);
    const sales = await today();
    await openTile(WATER);
    await page.click('.qty button', '+');
    c.ok(nb(await page.eval('document.querySelector(".big.sell").textContent')) === 'Vender · 3,00 €', 'sell button names the amount');
    await page.shot(shots + 'shop-card.png');
    await page.click('.big.sell');
    await page.waitFor('!document.querySelector(".card") && !document.querySelector("#toast").hidden');
    c.ok(nb(await page.eval('document.querySelector("#toast").textContent')).includes('Vendido: 2 × Agua mineral 500 ml · 3,00 €'), 'toast');
    c.ok(await stockOf(WATER) === before - 2, 'stock down by 2');
    c.ok(await today() === sales + 300, 'today +3,00');
    await page.shot(shots + 'shop-sold.png');
    await page.click('#toast button', 'Deshacer');
    await page.waitFor(`S.products.find((p) => p.name === ${JSON.stringify(WATER)}).stock === ${before}`);
    c.ok(await today() === sales, 'today back');
  });

  await c.step('own use takes stock out without a sale', async () => {
    const before = await stockOf(BAR);
    const sales = await today();
    await openTile(BAR);
    await page.click('.big.own');
    await page.waitFor('!document.querySelector(".card")');
    c.ok(nb(await page.eval('document.querySelector("#toast").textContent')).includes('Consumo propio: 1 × ' + BAR), 'toast');
    c.ok(await stockOf(BAR) === before - 1, 'stock down by 1');
    c.ok(await today() === sales, 'sales untouched');
  });

  await c.step('for whom: a known name as a button, a new one typed', async () => {
    await openTile(WATER);
    await page.waitFor('document.querySelectorAll(".who .chip").length >= 4');
    await page.click('.who .chip', 'Dani');
    c.ok(await page.eval('document.querySelector(".who .chip.on").textContent') === 'Dani', 'Dani picked');
    await page.click('.big.own');
    await page.waitFor('!document.querySelector(".card")');
    c.ok(nb(await page.eval('document.querySelector("#toast").textContent')).includes('→ Dani'), 'toast names Dani');
    await openTile(BAR);
    await page.eval(`(() => { const i = document.querySelector('.who-input'); i.value = 'Lucía'; i.dispatchEvent(new Event('input')); })()`);
    await page.click('.big.sell');
    await page.waitFor('!document.querySelector(".card")');
    c.ok(await page.eval('S.names[0]') === 'Lucía', 'new name offered first next time');
  });

  await c.step('statistics: who got what and when', async () => {
    await page.click('#statsBtn');
    await page.waitFor('document.querySelector(".stats .stats-cards") && document.querySelector(".stats-detail tbody tr")');
    const rows = () => page.eval('document.querySelectorAll(".stats-detail tbody tr").length');
    const today = await rows();
    c.ok(today >= 12, 'today listed: ' + today);
    c.ok(await page.eval('document.querySelectorAll(".stats-detail tr.undone").length') >= 1, 'the undone sale is struck through');
    c.ok(await page.eval(`Array.from(document.querySelectorAll('.stats-cols tbody tr')).some((r) => r.textContent.includes('Dani'))`), 'Dani in "Por persona"');
    await page.shot(shots + 'shop-stats.png');
    await page.click('.seg button', 'Consumo propio');
    await page.waitFor(`Array.from(document.querySelectorAll('.stats-detail .badge')).every((b) => b.classList.contains('own_use'))`);
    c.ok(true, 'only own use');
    await page.eval(`(() => { const s = document.querySelector('.person-filter'); s.value = 'Dani'; s.dispatchEvent(new Event('change')); })()`);
    await page.waitFor(`document.querySelectorAll('.stats-detail tbody tr').length >= 1 && Array.from(document.querySelectorAll('.stats-detail tbody tr td:last-child')).every((td) => td.textContent === 'Dani')`);
    c.ok(true, 'only Dani');
    // Both switches have a "Todo": the second one is the kind.
    await page.eval(`Array.from(document.querySelectorAll('.seg')[1].querySelectorAll('button')).find((b) => b.textContent === 'Todo').click()`);
    await sleep(400);
    await page.eval(`(() => { const s = document.querySelector('.person-filter'); s.value = ''; s.dispatchEvent(new Event('change')); })()`);
    await page.waitFor(`Array.from(document.querySelectorAll('.stats-detail .badge')).some((b) => b.classList.contains('sale'))`);
    await sleep(400);
    await page.eval(`Array.from(document.querySelectorAll('.seg')[0].querySelectorAll('button')).find((b) => b.textContent === 'Todo').click()`);
    await sleep(600);
    c.ok(await rows() > today, 'all days list more than today');
    await page.key('Escape');
  });

  await c.step('a new product with a photo and a new supplier', async () => {
    await page.click('#addBtn');
    await page.waitFor('document.querySelector(".form")');
    await page.shot(shots + 'shop-form.png');
    await page.eval(`(() => {
      const set = (i, v) => { const el = document.querySelectorAll('.form .field input')[i]; el.value = v; el.dispatchEvent(new Event('input')); };
      set(0, 'Proteína vegana 1 kg'); set(1, '29,90'); set(2, 'Veggie Nutrición'); set(3, '5');
    })()`);
    // The photo goes through the file field as a person would pick it.
    await page.click('.photo-btns .link', 'Añadir foto');
    const { root: doc } = await page.send('DOM.getDocument');
    const { nodeId } = await page.send('DOM.querySelector', { nodeId: doc.nodeId, selector: '#photoFile' });
    await page.send('DOM.setFileInputFiles', { nodeId, files: [root + 'run/shots/shop-card.png'] });
    await page.waitFor('document.querySelector(".photo-box img")');
    await page.click('.form .btn.primary');
    await page.waitFor(`Boolean(${tile('Proteína vegana 1 kg')})`);
    await page.waitFor(`${tile('Proteína vegana 1 kg')}.querySelector('img') && ${tile('Proteína vegana 1 kg')}.querySelector('img').complete`);
    const p = await page.eval(`S.products.find((x) => x.name === 'Proteína vegana 1 kg')`);
    c.ok(p.price_cents === 2990 && p.stock === 5 && p.supplier === 'Veggie Nutrición' && p.photo_version === 1, 'saved: ' + JSON.stringify(p));
    c.ok(await page.eval(`S.suppliers.includes('Veggie Nutrición')`), 'new supplier in the list');
    c.ok(await page.eval(`${tile('Proteína vegana 1 kg')}.querySelector('img').naturalWidth > 0`), 'photo on the tile');
  });

  await c.step('edit: a counted stock; then take the product out', async () => {
    await openTile('Proteína vegana 1 kg');
    await page.click('.card .link', 'Editar');
    await page.waitFor('document.querySelector(".form")');
    await page.eval(`(() => { const el = document.querySelectorAll('.form .field input')[3]; el.value = '7'; el.dispatchEvent(new Event('input')); })()`);
    await page.click('.form .btn.primary');
    await page.waitFor(`S.products.find((x) => x.name === 'Proteína vegana 1 kg').stock === 7`);
    c.ok(true, 'stock 7');
    await openTile('Proteína vegana 1 kg');
    await page.click('.card .link', 'Editar');
    await page.waitFor('document.querySelector(".form .btn.danger")');
    await page.click('.form .btn.danger');
    await page.waitFor('document.querySelector(".confirm")');
    await page.click('.confirm .btn.primary');
    await page.waitFor(`!${tile('Proteína vegana 1 kg')}`);
    c.ok(await page.eval('document.querySelectorAll(".tile").length') === 28, 'back to 28');
  });

  await c.step('a wrong price is refused on the form', async () => {
    await page.click('#addBtn');
    await page.waitFor('document.querySelector(".form")');
    await page.eval(`(() => { const i = document.querySelectorAll('.form .field input'); i[0].value = 'X'; i[1].value = 'abc'; })()`);
    await page.click('.form .btn.primary');
    await sleep(300);
    c.ok(await page.eval('document.querySelectorAll(".form .field input")[1].classList.contains("invalid")'), 'price marked');
    await page.key('Escape');
  });

  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
