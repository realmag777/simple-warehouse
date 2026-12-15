// Stage 6 screen check on the seeded demo (`stand.ps1 start -Seed 120`):
// the demo adds up on screen, backups run and restore from Ajustes, the
// backup indicator, the update tab.
import { mkdirSync, existsSync, readdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();
const nb = (s) => s.split(String.fromCharCode(160)).join(' ');

try {
  await page.open('http://127.0.0.1:8787/');
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelectorAll("#list .row").length > 5');

  await c.step('the seeded demo: 120 products, chips and figures agree', async () => {
    const counts = await page.eval(`(() => {
      const items = S.lists.products.items;
      return { all: items.length, active: items.filter(p => p.active).length, low: items.filter(p => p.active && p.stock <= p.min_stock).length,
        out: items.filter(p => p.active && p.stock <= 0).length, expiring: items.filter(p => p.expiring > 0).length };
    })()`);
    c.ok(counts.all === 120 && counts.active === 117, 'products ' + JSON.stringify(counts));
    c.ok(counts.out >= 2 && counts.low >= 5 && counts.expiring >= 1, 'zeros, lows and expiring lots: ' + JSON.stringify(counts));
    const low = await page.eval('document.querySelectorAll("#figures .figure .value")[4].textContent');
    c.ok(Number(low) === counts.low, 'top bar Stock bajo ' + low + ' = chip ' + counts.low);
    await page.shot(shots + 'stage6-demo-products.png');
    await page.click('#viewSwitch button', 'Documentos');
    await page.eval('S.docPeriod = "all"; renderChips(); renderList(true)');
    const docs = await page.eval('S.lists.documents.items.length');
    c.ok(docs > 1000, 'a year of documents: ' + docs);
    await page.shot(shots + 'stage6-demo-documents.png');
    await page.click('#statsToggle');
    await page.waitFor('document.querySelector("#statsPane .chart")');
    await sleep(500);
    await page.shot(shots + 'stage6-demo-stats.png');
    await page.click('#statsToggle');
  });

  await c.step('a backup now, then restore it from the list', async () => {
    await page.click('#settingsBtn');
    await page.click('.set-nav button', 'Copias de seguridad');
    await page.waitFor('document.querySelector(".set-content .btn.primary")');
    await page.click('.set-content .btn.primary', 'Hacer copia ahora');
    await page.waitFor('document.querySelector("#toast.ok") && document.querySelector("#toast").textContent.includes("Copia hecha")', 30000);
    const files = readdirSync(root + 'run/stand/data-demo/copias').filter((f) => /^almacen-copia-\d{4}-\d\d-\d\d(-\d{4})?\.zip$/.test(f));
    c.ok(files.length >= 1, 'zip in data-demo\\copias: ' + files.join(', '));
    await page.waitFor('document.querySelector(".set-content").textContent.includes("Última copia")');
    await page.shot(shots + 'stage6-backup.png');
    // Change something, then restore the copy.
    const before = await page.eval('S.lists.products.items.length');
    await page.eval(`api('POST', '/api/products', { name: 'Producto de prueba', active: true })`);
    await page.click('.set-content .btn', 'Restaurar');
    await page.waitFor('document.querySelector(".modal .tbl")');
    await page.eval('Array.from(document.querySelectorAll(".modal .tbl .btn")).pop().click()');
    await page.waitFor('document.querySelectorAll(".modal").length >= 3');
    await page.eval('Array.from(document.querySelectorAll(".modal-foot .btn.primary")).pop().click()');
    await page.waitFor('Array.from(document.querySelectorAll(".modal p")).some(p => p.textContent.startsWith("Restaurado"))', 30000);
    c.ok((await page.eval('Array.from(document.querySelectorAll(".modal p")).find(p => p.textContent.startsWith("Restaurado")).textContent')).includes('120 productos'), 'restored 120 products');
    await page.eval('Array.from(document.querySelectorAll(".modal-foot .btn.primary")).pop().click()');
    await sleep(1500);
    await page.waitFor('typeof S !== "undefined" && S.boot && S.lists.products.items.length > 0');
    c.ok(await page.eval('S.lists.products.items.length') === before, 'the test product is gone after the restore');
    c.ok(readdirSync(root + 'run/stand/data-demo').some((f) => f.startsWith('antes-de-restaurar-')), 'safety copy kept');
  });

  await c.step('the backup indicator is green after the copy', async () => {
    await page.eval('refreshStatus()');
    await page.waitFor('document.querySelector("#backupIndicator").classList.contains("green")');
    c.ok((await page.eval('document.querySelector("#backupIndicator").textContent')).startsWith('Copia:'), 'indicator text');
  });

  await c.step('the update tab names the drop folder', async () => {
    await page.click('#settingsBtn');
    await page.click('.set-nav button', 'Actualizaciones');
    await page.waitFor('document.querySelector(".set-content code")');
    c.ok((await page.eval('document.querySelector(".set-content code").textContent')).endsWith('actualizar'), 'drop folder');
    await page.shot(shots + 'stage6-update.png');
    await page.key('Escape');
  });

  c.ok(await page.eval('document.body.scrollHeight <= innerHeight'), 'no page scroll');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
