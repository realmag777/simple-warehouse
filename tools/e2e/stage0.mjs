// Stage 0 screen check: the empty program shows its top bar, the three list
// switches and an empty list; Ajustes opens. Screenshots go to run\shots\.
import { mkdirSync } from 'node:fs';
import { launch, checker } from './cdp.mjs';

const shots = new URL('../../run/shots/', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
mkdirSync(shots, { recursive: true });
const page = await launch();
const c = checker();
try {
  await page.open('http://127.0.0.1:8787/');
  await page.waitFor('document.querySelector("#clubName").textContent.length > 0');
  c.ok(await page.eval('document.title') === 'Almacén · Sparta Club ' + await page.eval('S.boot.version'), 'window title names program, club and version');
  c.ok(await page.eval('!document.querySelector("#demoBadge").hidden'), 'DEMO badge shown');
  c.ok(await page.eval('document.querySelectorAll("#viewSwitch button").length') === 3, 'three list switches');
  c.ok((await page.eval('document.querySelector("#list").textContent')).includes('Todavía no hay productos'), 'empty product list text');
  c.ok(await page.eval('document.querySelector("#newItem").textContent') === '+ Nuevo producto', 'main button');
  c.ok(await page.eval('document.body.scrollHeight <= innerHeight && document.body.scrollWidth <= innerWidth'), 'fits 1366x768 without page scroll');
  await page.shot(shots + 'stage0-main.png');
  await page.click('#viewSwitch button', 'Proveedores');
  c.ok(await page.eval('document.querySelector("#newItem").textContent') === '+ Nuevo proveedor', 'supplier list switch');
  await page.click('#settingsBtn');
  await page.waitFor('document.querySelector(".modal .set-nav")');
  c.ok(await page.eval('document.querySelector(".modal input.grow").value') === 'Sparta Club', 'Ajustes General shows the club name');
  await page.shot(shots + 'stage0-settings.png');
  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
