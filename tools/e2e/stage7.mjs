// Stage 7 check on the seeded demo: price labels, the member lookup on a
// sale (a stand-in members program on 127.0.0.1:8791, see run\sparta-ref),
// and `almacen.exe --mcp` talking JSON-RPC on stdin/stdout.
//
// The stand's settings.json must have "sparta_url": "http://127.0.0.1:8791"
// and "mcp": { "enabled": true }; the stand-in must be running.
import { mkdirSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { launch, checker } from './cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const shots = root + 'run/shots/';
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const page = await launch();
const c = checker();

// One MCP session: send JSON-RPC lines, collect the answers by id.
async function mcp(lines) {
  const child = spawn(root + 'run/stand/almacen.exe', ['--mcp'], { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true });
  let buffer = '';
  const answers = {};
  child.stdout.on('data', (chunk) => {
    buffer += chunk.toString('utf8');
    let at;
    while ((at = buffer.indexOf('\n')) >= 0) {
      const line = buffer.slice(0, at).trim();
      buffer = buffer.slice(at + 1);
      if (line) { const msg = JSON.parse(line); answers[msg.id] = msg; }
    }
  });
  for (const line of lines) child.stdin.write(JSON.stringify(line) + '\n');
  const ids = lines.filter((l) => l.id !== undefined).map((l) => l.id);
  for (let i = 0; i < 100 && !ids.every((id) => answers[id]); i++) await sleep(100);
  child.stdin.end();
  child.kill();
  return answers;
}
const toolText = (answer) => JSON.parse(answer.result.content[0].text);

try {
  await page.open('http://127.0.0.1:8787/');
  await page.waitFor('typeof S !== "undefined" && S.boot && document.querySelectorAll("#list .row").length > 5');

  await c.step('price labels from the product card', async () => {
    await page.type('#search', 'whey isolate');
    await page.click('#list .row', 'Whey Isolate');
    await page.waitFor('document.querySelector("#cardPane .card-actions")');
    await page.click('#cardPane .card-actions .btn', 'Etiqueta');
    await page.waitFor('document.querySelector(".modal .labels-scroll")');
    await page.eval(`(() => { const q = document.querySelector('.modal .labels-scroll input.qty'); q.value = '3'; q.dispatchEvent(new Event('input')); })()`);
    c.ok((await page.eval('document.querySelector(".modal .kv").textContent')).includes('3 etiquetas'), 'three labels');
    await page.shot(shots + 'stage7-labels-modal.png');
    await page.key('Escape');
  });

  await c.step('a sheet of labels for the low-stock list, saved as PDF', async () => {
    const ids = await page.eval(`(() => { S.lists.products.filter = 'all'; return S.lists.products.items.slice(0, 26).map(p => p.id); })()`);
    const res = await page.eval(`(async () => {
      const r = await fetch('/api/print/labels.pdf', { method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ start: 2, items: ${JSON.stringify(ids)}.map((id) => ({ id, copies: 1 })) }) });
      const b = new Uint8Array(await r.arrayBuffer());
      let s = ''; for (const x of b) s += String.fromCharCode(x);
      return { status: r.status, b64: btoa(s) };
    })()`);
    c.ok(res.status === 200, 'labels PDF');
    writeFileSync(root + 'run/labels-test.pdf', Buffer.from(res.b64, 'base64'));
    // 26 labels starting at position 3: 22 on the first sheet, 4 on the second.
    c.ok(Buffer.from(res.b64, 'base64').toString('latin1').includes('/Count 2 '), 'two sheets');
  });

  await c.step('the member lookup fills the customer of a sale', async () => {
    await page.key('F2');
    await page.waitFor('document.querySelector(".sale input.scan")');
    await page.type('.sale input.scan', await page.eval('S.lists.products.items.find(p => p.active && p.stock > 3).ean'), { enter: true });
    await page.click('.sale-extra .btn', 'Socio');
    await page.waitFor('document.querySelector(".member-lookup input")');
    await page.type('.member-lookup input', '104');
    await page.waitFor('document.querySelector(".member-list .choice")');
    await page.shot(shots + 'stage7-member.png');
    await page.click('.member-list .choice');
    await page.waitFor('document.querySelector(".sale-extra input").value.length > 0');
    const customer = await page.eval('[S.pane.sale.customer, S.pane.sale.customer_ref]');
    c.ok(customer[1] === '104' && customer[0].includes('Lucía'), 'member on the sale: ' + customer.join(' / '));
    await page.key('F9');
    await page.waitFor('document.querySelector(".last-sale")');
    const doc = await page.eval(`(async () => (await api('GET', '/api/documents/' + S.pane.last.id)).document)()`);
    c.ok(doc.customer_ref === '104' && doc.customer.includes('Martí'), 'stored on the sale');
  });

  await c.step('MCP: handshake, reading tools, a draft order', async () => {
    // A supplier with something to order and no open order yet.
    const sup = await page.eval(`(async () => (await api('GET', '/api/orders/proposal')).groups.find(g => g.supplier_id).supplier_id)()`);
    const answers = await mcp([
      { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'test', version: '1' } } },
      { jsonrpc: '2.0', method: 'notifications/initialized' },
      { jsonrpc: '2.0', id: 2, method: 'tools/list' },
      { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'search_products', arguments: { query: 'whey chocolate' } } },
      { jsonrpc: '2.0', id: 4, method: 'tools/call', params: { name: 'low_stock', arguments: {} } },
      { jsonrpc: '2.0', id: 5, method: 'tools/call', params: { name: 'sales_summary', arguments: {} } },
      { jsonrpc: '2.0', id: 6, method: 'tools/call', params: { name: 'expiring', arguments: { days: 30 } } },
      { jsonrpc: '2.0', id: 7, method: 'tools/call', params: { name: 'draft_order', arguments: { supplier_id: sup } } },
    ]);
    c.ok(answers[1] && answers[1].result.serverInfo.name === 'almacen', 'initialize');
    c.ok(answers[2] && answers[2].result.tools.length === 8, 'eight tools');
    c.ok(toolText(answers[3]).count >= 1, 'search found whey');
    const figures = await page.eval('S.overview.figures');
    c.ok(toolText(answers[4]).count === figures.low_stock, 'low stock agrees with the top bar (' + figures.low_stock + ')');
    c.ok(Math.round(toolText(answers[5]).sales_eur * 100) === figures.sales_month_cents, 'sales this month agree with the top bar');
    c.ok(toolText(answers[6]).lots.length >= 1, 'lots expiring');
    const draft = answers[7] && !answers[7].result.isError ? toolText(answers[7]) : null;
    c.ok(draft && /^P\d{4}-\d{4}$/.test(draft.draft), 'draft order ' + JSON.stringify(answers[7] && answers[7].result));
    await page.eval('reloadList("documents")');
    await sleep(500);
    const status = await page.eval(`S.lists.documents.items.find(d => d.display === ${JSON.stringify(draft && draft.draft)}).status`);
    c.ok(status === 'draft', 'the order is a draft');
  });

  await c.step('the owner confirms the draft on screen', async () => {
    await page.eval(`showDocument(S.lists.documents.items.find(d => d.status === 'draft').id)`);
    await page.waitFor('document.querySelector("#cardPane h1") && document.querySelector("#cardPane .meta").textContent.includes("Borrador")');
    await page.shot(shots + 'stage7-draft.png');
    await page.click('#cardPane .card-actions .btn.primary', 'Confirmar');
    await page.waitFor('document.querySelector("#cardPane .meta").textContent.includes("Abierto")');
  });

  await c.step('Claude cannot write anything else through the API', async () => {
    const answer = await page.eval(`(async () => {
      const r = await fetch('/api/documents', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Almacen-Actor': 'mcp' }, body: '{}' });
      return r.status;
    })()`);
    c.ok(answer === 403, 'POST /api/documents as MCP refused: ' + answer);
  });

  c.ok(page.consoleErrors.length === 0, 'no console errors: ' + page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
process.exit(c.summary() ? 0 : 1);
