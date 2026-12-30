// Screen check of the simple catalogue on the demo shop
// (`stand.ps1 start -Seed 1`): tiles, search, sell and own use signed with a
// password, undo, sold out, sellers in "Ajustes", statistics by seller,
// returns, the value of the stock, a new product with a fitted photo and a
// new supplier, a changed stock, removing a product.
import { mkdirSync, readFileSync } from 'node:fs';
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
const SELLER = '1234'; // Marta, the seller of the demo shop (src/seed.rs)
// The built-in administrator password, read from the only place it is written.
const ADMIN = readFileSync(root + 'crates/warehouse/src/db/sellers.rs', 'utf8').match(/DEFAULT_ADMIN_PASSWORD: &str = "([^"]+)"/)[1];

async function openTile(name) {
  await page.eval(`${tile(name)}.click()`);
  await page.waitFor('document.querySelector(".card")');
}
const fill = (selector, value) => page.eval(`(() => { const i = document.querySelector(${JSON.stringify(selector)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input')); })()`);
const toastText = async () => nb(await page.eval('document.querySelector("#toast").textContent'));
// Sign on the open product card and press Vender or Consumo propio.
async function sign(password, button) {
  await fill('.card .pass-input', password);
  await page.click(button);
}
// The administrator password asked before a product form or the stock value.
async function admin(password = ADMIN) {
  await page.waitFor('document.querySelector(".cam-layer .pass-input")');
  await fill('.cam-layer .pass-input', password);
  await page.click('.cam-layer .btn.primary');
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
    c.ok(await page.eval('Boolean(document.querySelector(".card .pass-input.invalid"))'), 'no password: not sold');
    await sign('0000', '.big.sell');
    await page.waitFor('document.querySelector("#toast.error")');
    c.ok(await stockOf(WATER) === before, 'wrong password: not sold');
    await sign(SELLER, '.big.sell');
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
    await sign(SELLER, '.big.own');
    await page.waitFor('!document.querySelector(".card")');
    c.ok(nb(await page.eval('document.querySelector("#toast").textContent')).includes('Consumo propio: 1 × ' + BAR), 'toast');
    c.ok(await stockOf(BAR) === before - 1, 'stock down by 1');
    c.ok(await today() === sales, 'sales untouched');
  });

  await c.step('a sold-out product cannot be sold', async () => {
    await openTile('Creatina monohidrato 500 g');
    c.ok(await page.eval('document.querySelector(".big.sell").disabled'), 'sale button grey');
    const status = await page.eval(`fetch('/api/products/' + S.products.find((p) => p.name === 'Creatina monohidrato 500 g').id + '/take', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ kind: 'sale', units: 1, password: '${SELLER}' }) }).then((r) => r.status)`);
    c.ok(status === 409, 'the server refuses it too: ' + status);
    await page.key('Escape');
  });

  await c.step('Ajustes: a new seller sells with their own password', async () => {
    await page.click('#adminBtn');
    await page.waitFor('document.querySelector(".admin .pass-input")');
    await fill('.admin .pass-input', SELLER);
    await page.click('.admin .btn.primary');
    await page.waitFor('document.querySelector(".admin .pass-input.invalid")');
    c.ok(true, 'a seller does not get in');
    await fill('.admin .pass-input', ADMIN);
    await page.click('.admin .btn.primary');
    await page.waitFor('document.querySelectorAll(".seller-list .seller-row").length === 1');
    await page.eval(`(() => { const row = Array.from(document.querySelectorAll('.admin .seller-row')).find((r) => r.querySelector('.btn.primary')); const i = row.querySelectorAll('input'); i[0].value = 'Dani'; i[1].value = '5678'; row.querySelector('.btn.primary').click(); })()`);
    await page.waitFor('document.querySelectorAll(".seller-list .seller-row").length === 2');
    c.ok(true, 'Dani added');
    await page.shot(shots + 'shop-admin.png');
    await page.key('Escape');
    await openTile(WATER);
    await page.click('.qty button', '+');
    await sign('5678', '.big.sell');
    await page.waitFor('!document.querySelector(".card")');
    c.ok((await toastText()).includes('Vendido: 2 × ' + WATER), 'Dani sold two waters');
  });

  await c.step('statistics: what was sold, when and by whom; a return', async () => {
    await page.click('#statsBtn');
    await page.waitFor('document.querySelector(".stats .stats-cards") && document.querySelector(".stats-detail tbody tr")');
    const rows = () => page.eval('document.querySelectorAll(".stats-detail tbody tr").length');
    const today = await rows();
    c.ok(today >= 10, 'today listed: ' + today);
    c.ok(await page.eval('document.querySelectorAll(".stats-detail tr.undone").length') >= 1, 'the undone sale is struck through');
    c.ok(await page.eval(`Array.from(document.querySelectorAll('.stats-cols tbody tr')).some((r) => r.textContent.includes('Dani'))`), 'Dani in "Por vendedor"');
    await page.shot(shots + 'shop-stats.png');
    await page.click('.seg button', 'Consumo propio');
    await page.waitFor(`Array.from(document.querySelectorAll('.stats-detail .badge')).every((b) => b.classList.contains('own_use'))`);
    c.ok(true, 'only own use');
    await page.eval(`Array.from(document.querySelectorAll('.seg')[1].querySelectorAll('button')).find((b) => b.textContent === 'Todo').click()`);
    await sleep(400);
    await page.eval(`(() => { const s = document.querySelector('.person-filter'); s.value = 'Dani'; s.dispatchEvent(new Event('change')); })()`);
    await page.waitFor(`document.querySelectorAll('.stats-detail tbody tr').length >= 1 && Array.from(document.querySelectorAll('.stats-detail tbody tr td:nth-child(6)')).every((td) => td.textContent === 'Dani')`);
    c.ok(true, 'only Dani');
    // One of Dani's two waters comes back: stock up, today's sales down.
    const before = await stockOf(WATER);
    const sales = await page.eval('S.today.sales_cents');
    await page.click('.stats-detail .ret-btn');
    await page.waitFor('document.querySelector(".ret-box")');
    await page.click('.ret-box .qty button', '−');
    await fill('.ret-box .pass-input', SELLER);
    await page.click('.ret-box .btn.primary');
    await page.waitFor(`!document.querySelector('.ret-box') && S.products.find((p) => p.name === ${JSON.stringify(WATER)}).stock === ${before + 1}`);
    c.ok(await page.eval('S.today.sales_cents') === sales - 150, 'one water back: today -1,50');
    await page.waitFor('document.querySelector(".stats-detail tbody tr td:nth-child(3)").textContent.includes("1")');
    c.ok(nb(await page.eval('document.querySelector(".stat.sale b").textContent')) === '1,50 €', 'Dani keeps one water sold');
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
    await admin(SELLER);
    await page.waitFor('document.querySelector(".cam-layer .pass-input.invalid")');
    c.ok(!(await page.eval('Boolean(document.querySelector(".form"))')), 'a seller cannot add products');
    await admin();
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
    await page.waitFor('document.querySelector(".crop-box .crop-img").style.width');
    await page.shot(shots + 'shop-crop.png');
    await page.click('.crop-box .btn.primary');
    await page.waitFor('!document.querySelector(".crop-box") && document.querySelector(".photo-box img")');
    await page.click('.form .btn.primary');
    await page.waitFor(`Boolean(${tile('Proteína vegana 1 kg')})`);
    await page.waitFor(`${tile('Proteína vegana 1 kg')}.querySelector('img') && ${tile('Proteína vegana 1 kg')}.querySelector('img').complete`);
    const p = await page.eval(`S.products.find((x) => x.name === 'Proteína vegana 1 kg')`);
    c.ok(p.price_cents === 2990 && p.stock === 5 && p.supplier === 'Veggie Nutrición' && p.photo_version === 1, 'saved: ' + JSON.stringify(p));
    c.ok(await page.eval(`S.suppliers.includes('Veggie Nutrición')`), 'new supplier in the list');
    c.ok(await page.eval(`${tile('Proteína vegana 1 kg')}.querySelector('img').naturalWidth === 600 && ${tile('Proteína vegana 1 kg')}.querySelector('img').naturalHeight === 600`), 'square photo on the tile');
    c.ok(await page.eval('document.querySelector(".tile .tile-name").textContent') === 'Proteína vegana 1 kg', 'the new product shows first');
  });

  await c.step('edit: a counted stock; then take the product out', async () => {
    await openTile('Proteína vegana 1 kg');
    await page.click('.card .link', 'Editar');
    await admin();
    await page.waitFor('document.querySelector(".form")');
    await page.eval(`(() => { const el = document.querySelectorAll('.form .field input')[3]; el.value = '7'; el.dispatchEvent(new Event('input')); })()`);
    await page.click('.form .btn.primary');
    await page.waitFor(`S.products.find((x) => x.name === 'Proteína vegana 1 kg').stock === 7`);
    c.ok(true, 'stock 7');
    await openTile('Proteína vegana 1 kg');
    await page.click('.card .link', 'Editar');
    await admin();
    await page.waitFor('document.querySelector(".form .btn.danger")');
    await page.click('.form .btn.danger');
    await page.waitFor('document.querySelector(".confirm")');
    await page.click('.confirm .btn.primary');
    await page.waitFor(`!${tile('Proteína vegana 1 kg')}`);
    c.ok(await page.eval('document.querySelectorAll(".tile").length') === 28, 'back to 28');
  });

  await c.step('a wrong price is refused on the form', async () => {
    await page.click('#addBtn');
    await admin();
    await page.waitFor('document.querySelector(".form")');
    await page.eval(`(() => { const i = document.querySelectorAll('.form .field input'); i[0].value = 'X'; i[1].value = 'abc'; })()`);
    await page.click('.form .btn.primary');
    await sleep(300);
    c.ok(await page.eval('document.querySelectorAll(".form .field input")[1].classList.contains("invalid")'), 'price marked');
    await page.key('Escape');
  });

  await c.step('the value of the stock only for the administrator', async () => {
    const shown = async () => nb(await page.eval('document.querySelector("#stockValue b").textContent'));
    c.ok(await shown() === '••••', 'hidden');
    await page.click('#stockValue');
    await admin();
    await page.waitFor('document.querySelector("#stockValue b").textContent.includes("€")');
    const cents = await page.eval('S.products.reduce((sum, p) => sum + Math.max(0, p.stock) * p.price_cents, 0)');
    c.ok(await shown() === nb(await page.eval(`money(${cents})`)), 'shown: ' + await shown());
    await page.shot(shots + 'shop-value.png');
    await page.click('#stockValue');
    c.ok(await shown() === '••••', 'hidden again');
  });

  // The browser reports the refused passwords and the refused sale (403, 409)
  // as network lines, not as script errors.
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
