// Minimal headless-browser driver for screen checks: starts Edge (or Chrome)
// with --headless=new and a throw-away profile, talks the DevTools protocol
// over the built-in WebSocket of Node 22+, and removes the profile at the end.
// No window ever appears on the screen.

import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BROWSERS = [
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function launch({ width = 1366, height = 768, port = 9341 } = {}) {
  const exe = BROWSERS.find((p) => existsSync(p));
  if (!exe) throw new Error('no Edge or Chrome found');
  const profile = mkdtempSync(join(tmpdir(), 'almacen-e2e-'));
  const child = spawn(exe, [
    '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check', '--hide-scrollbars',
    `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, `--window-size=${width},${height}`, 'about:blank',
  ], { stdio: 'ignore', windowsHide: true });

  let target = null;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(150);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((t) => t.type === 'page');
    } catch { /* not up yet */ }
  }
  if (!target) throw new Error('the browser did not start');

  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  let nextId = 1;
  const waiting = new Map();
  const consoleErrors = [];
  const downloads = [];
  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && waiting.has(msg.id)) {
      const { resolve, reject } = waiting.get(msg.id);
      waiting.delete(msg.id);
      if (msg.error) reject(new Error(JSON.stringify(msg.error))); else resolve(msg.result);
    } else if (msg.method === 'Runtime.exceptionThrown') {
      consoleErrors.push(msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text);
    } else if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
      consoleErrors.push(msg.params.args.map((a) => a.value ?? a.description).join(' '));
    } else if (msg.method === 'Browser.downloadProgress' && msg.params.state === 'completed') {
      downloads.push(msg.params.guid);
    }
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const id = nextId++;
    waiting.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
  await send('Runtime.enable');
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });

  const page = {
    consoleErrors,
    send,
    async goto(url) {
      await send('Page.navigate', { url });
      await sleep(400);
      await page.waitFor('document.readyState === "complete"');
    },
    // Open the program in the given interface mode (stages 0-7 check the
    // complete mode, stage 8 the simple one), then load it again.
    async open(url, { simple = false } = {}) {
      await page.goto(url);
      await page.waitFor('typeof api === "function"');
      await page.eval(`api('PUT', '/api/settings/interface', { simple: ${simple} })`);
      await page.goto(url);
    },
    async eval(expression) {
      const res = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
      if (res.exceptionDetails) throw new Error(res.exceptionDetails.exception?.description || res.exceptionDetails.text);
      return res.result.value;
    },
    async waitFor(expression, timeout = 8000) {
      const until = Date.now() + timeout;
      while (Date.now() < until) {
        try { if (await page.eval(`Boolean(${expression})`)) return true; } catch { /* page navigating */ }
        await sleep(100);
      }
      throw new Error('timeout waiting for: ' + expression);
    },
    async shot(file) {
      const res = await send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(file, Buffer.from(res.data, 'base64'));
      return file;
    },
    // Click the element matching a CSS selector (optionally the n-th one, or
    // the first whose text contains `text`).
    async click(selector, text) {
      const ok = await page.eval(`(() => {
        const all = Array.from(document.querySelectorAll(${JSON.stringify(selector)}));
        const el = ${text ? `all.find((e) => e.textContent.includes(${JSON.stringify(text)}))` : 'all[0]'};
        if (!el) return false;
        el.scrollIntoView({ block: 'center' });
        el.click();
        return true;
      })()`);
      if (!ok) throw new Error('nothing to click: ' + selector + (text ? ' / ' + text : ''));
      await sleep(250);
    },
    // Type into a focused or selected input as a keyboard (or scanner) would.
    async type(selector, text, { enter = false } = {}) {
      await page.eval(`document.querySelector(${JSON.stringify(selector)}).focus()`);
      await send('Input.insertText', { text });
      if (enter) await page.key('Enter');
      await sleep(200);
    },
    async key(key) {
      const codes = { Enter: 13, Escape: 27, ArrowDown: 40, ArrowUp: 38, F2: 113, F3: 114, F4: 115, F9: 120, Tab: 9 };
      const base = { key, code: key, windowsVirtualKeyCode: codes[key] || 0 };
      await send('Input.dispatchKeyEvent', { type: 'keyDown', ...base, text: key === 'Enter' ? '\r' : undefined });
      await send('Input.dispatchKeyEvent', { type: 'keyUp', ...base });
      await sleep(150);
    },
    async close() {
      try { await send('Browser.close'); } catch { /* already gone */ }
      try { ws.close(); } catch { /* closed */ }
      // Wait for the browser to let go of its profile, then remove it.
      await Promise.race([new Promise((r) => child.once('exit', r)), sleep(5000)]);
      child.kill();
      for (let attempt = 0; attempt < 20; attempt++) {
        try { rmSync(profile, { recursive: true, force: true }); return; } catch { await sleep(300); }
      }
      console.log('WARN: could not remove the browser profile ' + profile);
    },
  };
  return page;
}

// Small assertion helper that collects results instead of stopping at the first one.
export function checker() {
  const results = [];
  return {
    ok(cond, what) { results.push({ ok: Boolean(cond), what }); if (!cond) console.log('FAIL', what); },
    async step(what, fn) {
      try { await fn(); results.push({ ok: true, what }); } catch (err) { results.push({ ok: false, what: what + ': ' + err.message }); console.log('FAIL', what, err.message); }
    },
    summary() {
      const failed = results.filter((r) => !r.ok);
      console.log(`${results.length - failed.length}/${results.length} checks passed`);
      return failed.length === 0;
    },
  };
}
