'use strict';

/* Almacén, simple catalogue. One screen: the products as tiles, like a shop,
 * a search on top and a green + to add a product. A tile opens the product:
 * choose how many, then "Vender" or "Consumo propio" (taken by the family or
 * staff: out of stock without a sale). Every action can be undone from the
 * message that confirms it. */

const S = { boot: null, dict: {}, products: [], suppliers: [], today: null, query: '', modal: null, fresh: [], showValue: false };
const $ = (id) => document.getElementById(id);

function t(key, args) {
  // Singular form when the count is exactly one ("1 ud.", "1 vendida").
  if (args && String(args.n) === '1' && Object.prototype.hasOwnProperty.call(S.dict, key + '_one')) key += '_one';
  let text = Object.prototype.hasOwnProperty.call(S.dict, key) ? S.dict[key] : key;
  if (args) for (const [name, value] of Object.entries(args)) text = text.split('{' + name + '}').join(String(value));
  return text;
}

function h(tag, props, ...children) {
  const el = document.createElement(tag);
  // No browser suggestions in any field of the program.
  if (tag === 'input' && !(props && props.autocomplete)) el.setAttribute('autocomplete', 'off');
  for (const [key, value] of Object.entries(props || {})) {
    if (value === null || value === undefined || value === false) continue;
    if (key === 'class') el.className = value;
    else if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
    else if (key === 'dataset') Object.assign(el.dataset, value);
    else if (value === true) el.setAttribute(key, '');
    else el.setAttribute(key, value);
  }
  for (const child of children.flat(Infinity)) {
    if (child === null || child === undefined || child === false) continue;
    el.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return el;
}

let moneyFormat = null;
const money = (cents) => moneyFormat.format((cents || 0) / 100);
const amountText = (cents) => ((cents || 0) / 100).toFixed(2).replace('.', ',');
function parseMoney(text) {
  const clean = String(text || '').trim().replace(/\s|€/g, '').replace(/\.(?=\d{3}(\D|$))/g, '').replace(',', '.');
  if (clean === '') return 0;
  if (!/^\d+(\.\d{0,2})?$/.test(clean)) return null;
  return Math.round(Number(clean) * 100);
}
// A password field the browser does not see as one: plain text drawn as
// dots, so Chrome offers neither to save the password nor suggestions.
function secretInput(cls, placeholder) {
  return h('input', {
    type: 'text', class: ('secret ' + (cls || '')).trim(), placeholder, autocomplete: 'off',
    autocapitalize: 'off', spellcheck: 'false', 'data-lpignore': 'true', 'data-form-type': 'other',
  });
}
const normalize = (text) => String(text || '').toLowerCase().normalize('NFD').replace(/\p{M}/gu, '');

async function api(method, url, body, raw, headers) {
  const options = { method, headers: Object.assign({}, headers || {}) };
  if (raw) { options.body = raw; options.headers['Content-Type'] = raw.type || 'application/octet-stream'; }
  else if (body !== undefined) { options.body = JSON.stringify(body); options.headers['Content-Type'] = 'application/json'; }
  const res = await fetch(url, options);
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(t(data.error || 'error.database'));
  return data;
}

// ----------------------------------------------------------------- toast

let toastTimer = null;
function toast(text, { error = false, action = null } = {}) {
  const el = $('toast');
  el.className = 'toast' + (error ? ' error' : '');
  el.replaceChildren(h('span', null, text), ...(action ? [h('button', { type: 'button', onclick: () => { hideToast(); action.run(); } }, action.label)] : []));
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(hideToast, action ? 10000 : 3500);
}
function hideToast() { $('toast').hidden = true; }
const showError = (err) => toast(err.message || String(err), { error: true });

// ----------------------------------------------------------------- pictures

// A product without a photo still has a picture: a colour of its own and an
// emoji guessed from its name, so the catalogue reads by images.
const EMOJI = [
  [/agua/, '💧'], [/isoton|energet|bebida|refresco|zumo/, '🥤'], [/batido|leche/, '🥛'], [/whey|protein|proteina|isolate|caseina/, '💪'],
  [/barrita|chocolate/, '🍫'], [/creatina/, '🧪'], [/pre-entreno|preentreno|cafeina/, '⚡'],
  [/bcaa|capsula|vitamina|omega/, '💊'], [/shaker|botella|bidon/, '🧴'], [/guante/, '🧤'], [/toalla/, '🧺'],
  [/candado|taquilla/, '🔒'], [/camiseta|sudadera|top/, '👕'], [/pantalon|malla|short/, '🩳'], [/cinta|muneca|munequera/, '🎗️'],
  [/calcetin/, '🧦'], [/gorra/, '🧢'], [/comba|cuerda/, '➰'], [/fruta|platano|manzana/, '🍌'],
];
function emojiFor(name) {
  const n = normalize(name);
  for (const [re, emoji] of EMOJI) if (re.test(n)) return emoji;
  return '📦';
}
function hueFor(text) {
  let hash = 0;
  for (const ch of text) hash = (hash * 31 + ch.charCodeAt(0)) % 360;
  return hash;
}
function picture(p, cls) {
  if (p.photo_version) {
    return h('div', { class: 'pic ' + (cls || '') }, h('img', { src: '/api/products/' + p.id + '/photo?v=' + p.photo_version, alt: p.name, loading: 'lazy' }));
  }
  const hue = hueFor(normalize(p.name).split(' ')[0] || 'x');
  return h('div', { class: 'pic ' + (cls || ''), style: `background: linear-gradient(160deg, hsl(${hue} 70% 92%), hsl(${(hue + 30) % 360} 65% 80%))` },
    h('span', { class: 'emoji' }, emojiFor(p.name)));
}

function stockLabel(p) {
  if (p.stock <= 0) return h('span', { class: 'stock out' }, t('shop.out'));
  return h('span', { class: 'stock' + (p.stock <= 3 ? ' low' : '') }, t('shop.left', { n: p.stock }));
}

// ------------------------------------------------------------- catalogue

// Products added since the window was opened stay first, newest on top,
// until the page is reloaded; then they take their place by name.
function catalogOrder() {
  if (!S.fresh.length) return S.products;
  const rank = (p) => S.fresh.indexOf(p.id);
  const fresh = S.products.filter((p) => rank(p) >= 0).sort((a, b) => rank(b) - rank(a));
  return fresh.concat(S.products.filter((p) => rank(p) < 0));
}

function visible() {
  const tokens = normalize(S.query).split(/\s+/).filter(Boolean);
  const all = catalogOrder();
  if (!tokens.length) return all;
  return all.filter((p) => {
    const text = normalize(p.name + ' ' + p.supplier);
    return tokens.every((tok) => text.includes(tok));
  });
}

function renderCatalog() {
  const list = visible();
  const box = $('catalog');
  if (!S.products.length) { box.replaceChildren(h('div', { class: 'empty' }, t('shop.empty'))); return; }
  if (!list.length) { box.replaceChildren(h('div', { class: 'empty' }, t('shop.none_match', { q: S.query.trim() }))); return; }
  box.replaceChildren(...list.map((p) => h('button', { class: 'tile', type: 'button', dataset: { id: p.id }, onclick: () => openProduct(p.id) },
    picture(p),
    h('div', { class: 'tile-body' },
      h('div', { class: 'tile-name' }, p.name),
      h('div', { class: 'tile-foot' }, h('span', { class: 'tile-price' }, money(p.price_cents)), stockLabel(p))))));
}

function renderToday() {
  $('todaySales').replaceChildren(S.today ? h('span', null, t('shop.today', { m: '' }), h('b', null, money(S.today.sales_cents))) : '');
  // Value of the stock at the sale price: every sale, return, own use and
  // edit reloads the catalogue, so it is always the stock of this moment.
  // A stock below zero counts as nothing.
  // Only the administrator sees it: hidden until the administrator password
  // is typed, then shown for a short while (or until clicked again).
  const value = S.products.reduce((sum, p) => sum + Math.max(0, p.stock || 0) * p.price_cents, 0);
  $('stockValue').replaceChildren(h('span', null, t('shop.stock_value') + ' '), h('b', null, S.showValue ? money(value) : '••••'));
  $('stockValue').title = t(S.showValue ? 'shop.stock_value_hint' : 'shop.stock_value_locked');
}

const SHOW_VALUE_MS = 30 * 1000;
let hideValueTimer = null;
function toggleStockValue() {
  const hide = () => { S.showValue = false; clearTimeout(hideValueTimer); renderToday(); };
  if (S.showValue) { hide(); return; }
  askAdmin(() => {
    S.showValue = true;
    renderToday();
    clearTimeout(hideValueTimer);
    hideValueTimer = setTimeout(hide, SHOW_VALUE_MS);
  }, t('shop.stock_value_ask'));
}

async function loadCatalog() {
  const data = await api('GET', '/api/catalog');
  S.products = data.products;
  S.suppliers = data.suppliers;
  S.today = data.today;
  renderCatalog();
  renderToday();
}

// ------------------------------------------------------------- statistics

// Who got what and when: sales and own use of a period, with totals overall,
// per seller and per product, and every line with its time and seller.
const PERIODS = ['today', 'yesterday', 'week', 'month', 'all'];

function isoDay(date) {
  return date.getFullYear() + '-' + String(date.getMonth() + 1).padStart(2, '0') + '-' + String(date.getDate()).padStart(2, '0');
}
function periodRange(period) {
  const today = new Date(S.boot.today + 'T12:00:00');
  const shift = (days) => { const d = new Date(today); d.setDate(d.getDate() + days); return isoDay(d); };
  switch (period) {
    case 'yesterday': return [shift(-1), shift(-1)];
    case 'week': return [shift(-6), S.boot.today];
    case 'month': return [S.boot.today.slice(0, 8) + '01', S.boot.today];
    case 'all': return ['2000-01-01', S.boot.today];
    default: return [S.boot.today, S.boot.today];
  }
}
const statDate = (iso) => iso.slice(8, 10) + '/' + iso.slice(5, 7) + (iso.slice(0, 4) === S.boot.today.slice(0, 4) ? '' : '/' + iso.slice(0, 4));

function openStats() {
  const f = { period: 'today', kind: '', seller: '' };
  const body = h('div', { class: 'stats-body' });
  const segment = (values, current, label, pick) => h('div', { class: 'seg' }, values.map((v) => h('button', {
    class: v === current ? 'on' : '', type: 'button', onclick: () => pick(v),
  }, t(label + (v || 'all')))));
  const draw = async () => {
    const [from, to] = periodRange(f.period);
    let data;
    try {
      data = await api('GET', `/api/history?from=${from}&to=${to}&kind=${f.kind}&seller=${encodeURIComponent(f.seller)}`);
    } catch (err) { showError(err); return; }
    if (!S.modal) return;
    const seller = h('select', { class: 'person-filter', onchange: (e) => { f.seller = e.target.value; draw(); } },
      h('option', { value: '' }, t('stats.all_sellers')),
      data.sellers.map((name) => h('option', { value: name }, name)),
      h('option', { value: '-' }, t('stats.no_seller')));
    seller.value = f.seller;
    const tot = data.totals;
    const nameOf = (p) => p || t('stats.no_seller');
    const kindBadge = (kind) => h('span', { class: 'badge ' + kind }, t('stats.badge_' + kind));
    body.replaceChildren(
      h('div', { class: 'stats-filters' },
        segment(PERIODS, f.period, 'period.', (v) => { f.period = v; draw(); }),
        segment(['', 'sale', 'own_use'], f.kind, 'stats.kind_', (v) => { f.kind = v; draw(); }),
        seller),
      // Sales are sales only; returns are counted apart, never taken off.
      h('div', { class: 'stats-cards' + (tot.returns_units ? ' three' : '') },
        h('div', { class: 'stat sale' }, h('span', { class: 'k' }, t('stats.sales')), h('b', null, money(tot.sales_cents)), h('span', { class: 'sub' }, t('stats.units', { n: tot.sales_units }))),
        tot.returns_units ? h('div', { class: 'stat return' }, h('span', { class: 'k' }, t('stats.returns')), h('b', null, money(tot.returns_cents)), h('span', { class: 'sub' }, t('stats.units', { n: tot.returns_units }))) : null,
        h('div', { class: 'stat own' }, h('span', { class: 'k' }, t('stats.own')), h('b', null, t('stats.units', { n: tot.own_units })), h('span', { class: 'sub' }, t('stats.own_value', { m: money(tot.own_value_cents) })))),
      data.entries.length ? h('div', { class: 'stats-cols' },
        h('section', null, h('h3', null, t('stats.by_seller')),
          h('table', { class: 'tbl' },
            h('thead', null, h('tr', null, h('th', null, t('stats.seller')), h('th', { class: 'num' }, t('stats.sold')), h('th', { class: 'num' }, t('stats.took')))),
            h('tbody', null, data.by_seller.map((p) => h('tr', { class: 'clickable', onclick: () => { f.seller = p.seller || '-'; draw(); } },
              h('td', { class: p.seller ? '' : 'muted' }, nameOf(p.seller)),
              h('td', { class: 'num' }, p.sales_units ? money(p.sales_cents) + ' · ' + t('stats.units', { n: p.sales_units }) : '—'),
              h('td', { class: 'num' }, p.own_units ? t('stats.units', { n: p.own_units }) + ' · ' + money(p.own_value_cents) : '—')))))),
        h('section', null, h('h3', null, t('stats.top')),
          h('div', { class: 'top-list' }, data.by_product.map((p) => h('div', { class: 'top-item' },
            picture({ id: p.product_id, name: p.product, photo_version: p.photo_version }, 'mini'),
            h('span', { class: 'grow' }, p.product),
            h('span', { class: 'muted' }, [p.sales_units ? t('stats.sold_n', { n: p.sales_units }) : '', p.own_units ? t('stats.taken_n', { n: p.own_units }) : ''].filter(Boolean).join(' · '))))))) : null,
      h('section', { class: 'stats-detail' }, h('h3', null, t('stats.detail')),
        data.entries.length
          ? h('table', { class: 'tbl' },
            h('thead', null, h('tr', null, h('th', null, t('stats.when')), h('th', null, t('stats.product')), h('th', null, t('stats.what')),
              h('th', { class: 'num' }, t('stats.units_col')), h('th', { class: 'num' }, t('stats.amount')), h('th', null, t('stats.seller')), h('th', null, ''))),
            h('tbody', null, data.entries.map((e) => {
              const left = e.units - e.returned;
              const canReturn = e.kind === 'sale' && !e.return_of && !e.undone && left > 0;
              return h('tr', { class: e.undone ? 'undone' : '' },
                h('td', { class: 'nowrap' }, statDate(e.date) + ' ' + e.time),
                h('td', null, h('span', { class: 'prod' }, picture({ id: e.product_id, name: e.product, photo_version: e.photo_version }, 'mini'), e.product)),
                h('td', null, kindBadge(e.return_of ? 'return' : e.kind),
                  e.undone ? h('span', { class: 'muted small' }, ' ' + t('stats.undone')) : null,
                  e.returned ? h('span', { class: 'muted small' }, ' ' + t('stats.returned_n', { n: e.returned })) : null),
                h('td', { class: 'num' }, String(e.units)),
                h('td', { class: 'num' }, money(e.amount_cents)),
                h('td', { class: e.seller ? '' : 'muted' }, e.seller || '—'),
                h('td', { class: 'num' }, canReturn
                  ? h('button', { class: 'ret-btn', type: 'button', onclick: () => openReturn(e, left, draw) }, t('stats.return_btn'))
                  : null));
            })))
          : h('p', { class: 'muted empty-note' }, t('stats.empty')),
        data.more ? h('p', { class: 'muted small' }, t('stats.more')) : null));
  };
  openModal(h('div', { class: 'stats' }, h('h2', null, t('stats.title')), body), 'wide');
  draw();
}

// ------------------------------------------------------------- returns

// A return (devolución) from the statistics: how many units come back
// (all that is left of the sale by default), signed with a seller's or the
// administrator's password. The units go back into stock; the money given
// back leaves today's sales. An exchange is a return plus a new sale.
function openReturn(e, left, redraw) {
  let units = left;
  const n = h('span', { class: 'n' }, String(units));
  const amount = h('div', { class: 'ret-amount' });
  const setUnits = (v) => {
    units = Math.max(1, Math.min(left, v));
    n.textContent = String(units);
    amount.textContent = t('ret.amount', { m: money(units * e.price_cents) });
  };
  const pass = secretInput('pass-input', t('card.password'));
  const ok = h('button', { class: 'btn primary', type: 'button' }, t('ret.ok'));
  const layer = h('div', { class: 'cam-layer' },
    h('div', { class: 'cam-box ret-box' },
      h('h2', null, t('ret.title')),
      h('div', { class: 'prod' }, picture({ id: e.product_id, name: e.product, photo_version: e.photo_version }, 'mini'),
        h('b', null, e.product)),
      h('p', { class: 'muted' }, t('ret.sold', { n: e.units, date: statDate(e.date) + ' ' + e.time, m: money(e.amount_cents) })),
      left > 1 ? h('div', { class: 'qty' },
        h('span', { class: 'label' }, t('ret.units')),
        h('button', { type: 'button', onclick: () => setUnits(units - 1) }, '−'), n,
        h('button', { type: 'button', onclick: () => setUnits(units + 1) }, '+')) : null,
      amount,
      pass,
      h('div', { class: 'form-actions' }, h('button', { class: 'btn', type: 'button', onclick: () => close() }, t('app.cancel')), ok)));
  const onKey = (ev) => {
    if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); close(); }
    else if (ev.key === 'Enter' && document.activeElement === pass) { ev.preventDefault(); ok.click(); }
  };
  const close = () => { document.removeEventListener('keydown', onKey, true); layer.remove(); };
  ok.addEventListener('click', async () => {
    if (!pass.value) { pass.classList.add('invalid'); pass.focus(); toast(t('card.password_needed'), { error: true }); return; }
    try {
      await api('POST', '/api/movements/' + e.id + '/return', { units, password: pass.value });
      close();
      toast(t('done.returned', { n: units, name: e.product, m: money(units * e.price_cents) }));
      await loadCatalog();
      redraw();
    } catch (err) { pass.value = ''; pass.classList.add('invalid'); pass.focus(); showError(err); }
  });
  setUnits(left);
  document.addEventListener('keydown', onKey, true);
  document.body.append(layer);
  setTimeout(() => pass.focus(), 0);
}

// ------------------------------------------------------- Ajustes (admin)

// The administrator password opens the list of sellers: add, rename, new
// password, remove; and a new administrator password. The password is kept
// only while this window is open.
function openAdmin() {
  let admin = '';
  const body = h('div', { class: 'admin-body' });
  const call = (url, extra) => api('POST', url, Object.assign({ admin }, extra || {}));

  const login = () => {
    const pw = secretInput('pass-input', t('admin.admin_password'));
    const enter = async () => {
      try { const data = await api('POST', '/api/admin/sellers', { admin: pw.value }); admin = pw.value; draw(data.sellers); }
      catch (err) { pw.value = ''; pw.classList.add('invalid'); pw.focus(); showError(err); }
    };
    pw.addEventListener('keydown', (e) => { if (e.key === 'Enter') enter(); });
    body.replaceChildren(h('p', { class: 'muted' }, t('admin.enter_text')), pw,
      h('div', { class: 'form-actions' }, h('button', { class: 'btn primary', type: 'button', onclick: enter }, t('admin.enter'))));
    setTimeout(() => pw.focus(), 0);
  };

  const draw = (sellers) => {
    const rows = sellers.map((s) => {
      const name = h('input', { type: 'text', maxlength: '40', value: s.name, autocomplete: 'off' });
      const pw = secretInput('', t('admin.new_password'));
      const save = async () => {
        try { draw((await call('/api/admin/sellers/' + s.id, { name: name.value, password: pw.value })).sellers); toast(t('admin.saved')); }
        catch (err) { showError(err); }
      };
      const remove = async () => {
        if (!window.confirm(t('admin.remove_confirm', { name: s.name }))) return;
        try { draw((await call('/api/admin/sellers/' + s.id + '/remove')).sellers); toast(t('admin.removed')); }
        catch (err) { showError(err); }
      };
      return h('div', { class: 'seller-row' }, name, pw,
        h('button', { class: 'btn', type: 'button', onclick: save }, t('admin.save')),
        h('button', { class: 'btn danger', type: 'button', onclick: remove }, t('admin.remove')));
    });
    const newName = h('input', { type: 'text', maxlength: '40', placeholder: t('admin.name'), autocomplete: 'off' });
    const newPw = secretInput('', t('admin.password'));
    const add = async () => {
      try { draw((await call('/api/admin/sellers/add', { name: newName.value, password: newPw.value })).sellers); toast(t('admin.added')); }
      catch (err) { showError(err); }
    };
    const own1 = secretInput('', t('admin.new_admin_password'));
    const own2 = secretInput('', t('admin.repeat'));
    const changeOwn = async () => {
      if (own1.value !== own2.value) { toast(t('admin.mismatch'), { error: true }); return; }
      try { await call('/api/admin/password', { password: own1.value }); admin = own1.value; own1.value = ''; own2.value = ''; toast(t('admin.changed')); }
      catch (err) { showError(err); }
    };
    body.replaceChildren(
      h('h3', null, t('admin.sellers')),
      rows.length ? h('div', { class: 'seller-list' }, rows) : h('p', { class: 'muted' }, t('admin.none')),
      h('h3', null, t('admin.add')),
      h('div', { class: 'seller-row' }, newName, newPw, h('button', { class: 'btn primary', type: 'button', onclick: add }, t('admin.add_btn'))),
      h('h3', null, t('admin.change_own')),
      h('div', { class: 'seller-row' }, own1, own2, h('button', { class: 'btn', type: 'button', onclick: changeOwn }, t('admin.change_btn'))));
  };

  openModal(h('div', { class: 'admin' }, h('h2', null, t('admin.title')), body), 'wide');
  login();
}

// ----------------------------------------------------------------- modals

function openModal(content, cls) {
  closeModal();
  const back = h('div', { class: 'modal-back', onmousedown: (e) => { if (e.target === back) closeModal(); } },
    h('div', { class: 'modal ' + (cls || '') }, h('button', { class: 'close', type: 'button', title: '×', onclick: closeModal }, '×'), content));
  $('modalRoot').replaceChildren(back);
  S.modal = back;
  return back;
}
function closeModal() {
  if (!S.modal) return;
  S.modal = null;
  $('modalRoot').replaceChildren();
}

function confirmBox(title, text, yes) {
  return new Promise((resolve) => {
    const done = (answer) => { closeModal(); resolve(answer); };
    openModal(h('div', { class: 'confirm' }, h('h2', null, title), h('p', null, text),
      h('div', { class: 'form-actions' },
        h('button', { class: 'btn', type: 'button', onclick: () => done(false) }, t('app.cancel')),
        h('button', { class: 'btn primary', type: 'button', onclick: () => done(true) }, yes))), 'small');
  });
}

// ------------------------------------------------------- product: sell / own use

function openProduct(id) {
  const p = S.products.find((x) => x.id === id);
  if (!p) return;
  let units = 1;
  const n = h('span', { class: 'n' }, '1');
  // A sale is signed with a seller's password, own use with the administrator's.
  const pass = secretInput('pass-input', t('card.password'));
  const sell = h('button', { class: 'big sell', type: 'button', onclick: () => act(p, 'sale', units, pass) });
  const setUnits = (value) => {
    units = Math.max(1, Math.min(99, value));
    n.textContent = String(units);
    // Sold out, or more than is left: no sale.
    if (p.stock <= 0) { sell.disabled = true; sell.textContent = t('card.sold_out'); }
    else if (units > p.stock) { sell.disabled = true; sell.textContent = t('card.only_left', { n: p.stock }); }
    else { sell.disabled = false; sell.textContent = t('card.sell', { m: money(units * p.price_cents) }); }
  };
  pass.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !sell.disabled) sell.click(); });
  setUnits(1);
  openModal(h('div', { class: 'card' },
    picture(p),
    h('div', { class: 'card-info' },
      h('h2', { class: 'card-name' }, p.name),
      h('div', { class: 'card-price' }, money(p.price_cents)),
      h('div', { class: 'card-meta' },
        stockLabel(p),
        p.supplier ? h('span', null, t('card.supplier', { name: p.supplier })) : null),
      h('div', { class: 'qty' },
        h('span', { class: 'label' }, t('card.units')),
        h('button', { type: 'button', onclick: () => setUnits(units - 1) }, '−'),
        n,
        h('button', { type: 'button', onclick: () => setUnits(units + 1) }, '+')),
      pass,
      sell,
      h('button', { class: 'big own', type: 'button', onclick: () => act(p, 'own_use', units, pass) }, t('card.own_use')),
      h('div', { class: 'hint' }, t('card.own_use_hint')),
      h('button', { class: 'link', type: 'button', onclick: () => askAdmin((admin) => openForm(p, admin)) }, t('card.edit')))));
  setTimeout(() => pass.focus(), 0);
}

async function act(p, kind, units, pass) {
  if (!pass.value) { pass.classList.add('invalid'); pass.focus(); toast(t('card.password_needed'), { error: true }); return; }
  try {
    const moved = await api('POST', '/api/products/' + p.id + '/take', { kind, units, password: pass.value });
    closeModal();
    await loadCatalog();
    const text = (kind === 'sale'
      ? t('done.sale', { n: units, name: p.name, m: money(units * p.price_cents) })
      : t('done.own_use', { n: units, name: p.name }));
    toast(text, { action: { label: t('done.undo'), run: () => undo(moved.id) } });
  } catch (err) { pass.value = ''; pass.classList.add('invalid'); pass.focus(); showError(err); }
}

async function undo(movementId) {
  try {
    await api('POST', '/api/movements/' + movementId + '/undo');
    await loadCatalog();
    toast(t('done.undone'));
  } catch (err) { showError(err); }
}

// ------------------------------------------------------------ photo frame

// Fit a photo to the square of the tiles before it is saved: drag it to
// move it, the slider or the mouse wheel to bring it closer. What is inside
// the frame is what the catalogue shows; empty space stays white.
const FRAME_OUT = 900;
function openCropper(blob, onDone) {
  const url = URL.createObjectURL(blob);
  const img = h('img', { class: 'crop-img', alt: '', draggable: 'false' });
  const frame = h('div', { class: 'crop-frame' }, img);
  const zoom = h('input', { type: 'range', class: 'crop-zoom', min: '0', max: '100', value: '0' });
  const use = h('button', { class: 'btn primary', type: 'button' }, t('crop.use'));
  const reset = h('button', { class: 'btn', type: 'button' }, t('crop.reset'));
  const layer = h('div', { class: 'cam-layer' },
    h('div', { class: 'cam-box crop-box' },
      h('h2', null, t('crop.title')),
      h('p', { class: 'muted crop-hint' }, t('crop.hint')),
      frame,
      h('label', { class: 'crop-zoom-row' }, h('span', null, '−'), zoom, h('span', null, '+')),
      h('div', { class: 'form-actions' },
        reset,
        h('button', { class: 'btn', type: 'button', onclick: () => close() }, t('app.cancel')), use)));
  // Image size (w, h), frame side F; scale from "whole photo visible" (fit)
  // up to 4 × "frame filled" (cover); x, y = top-left corner in the frame.
  let w = 0, ht = 0, F = 0, fit = 1, cover = 1, scale = 1, x = 0, y = 0;
  // Any point of the photo can come to the centre of the frame (a product
  // in a corner of the shot too); what is left over is white.
  const clamp = () => {
    x = Math.min(F / 2, Math.max(F / 2 - w * scale, x));
    y = Math.min(F / 2, Math.max(F / 2 - ht * scale, y));
  };
  const draw = () => {
    clamp();
    img.style.width = (w * scale) + 'px';
    img.style.height = (ht * scale) + 'px';
    img.style.transform = `translate(${x}px, ${y}px)`;
  };
  const scaleFor = (v) => fit * Math.pow((cover * 4) / fit, v / 100);
  const zoomTo = (newScale, cx, cy) => {
    // Keep the point under (cx, cy) where it is.
    const k = newScale / scale;
    x = cx - (cx - x) * k;
    y = cy - (cy - y) * k;
    scale = newScale;
    draw();
  };
  const toSlider = () => { zoom.value = String(Math.round(100 * Math.log(scale / fit) / Math.log((cover * 4) / fit))); };
  const start = () => {
    F = frame.clientWidth;
    w = img.naturalWidth;
    ht = img.naturalHeight;
    fit = Math.min(F / w, F / ht);
    cover = Math.max(F / w, F / ht);
    scale = cover;
    x = (F - w * scale) / 2;
    y = (F - ht * scale) / 2;
    toSlider();
    draw();
  };
  zoom.addEventListener('input', () => zoomTo(scaleFor(Number(zoom.value)), F / 2, F / 2));
  frame.addEventListener('wheel', (e) => {
    e.preventDefault();
    const r = frame.getBoundingClientRect();
    const next = Math.min(cover * 4, Math.max(fit, scale * (e.deltaY < 0 ? 1.08 : 1 / 1.08)));
    zoomTo(next, e.clientX - r.left, e.clientY - r.top);
    toSlider();
  }, { passive: false });
  let drag = null;
  frame.addEventListener('pointerdown', (e) => { drag = { px: e.clientX, py: e.clientY, x, y }; frame.setPointerCapture(e.pointerId); frame.classList.add('dragging'); });
  frame.addEventListener('pointermove', (e) => { if (!drag) return; x = drag.x + e.clientX - drag.px; y = drag.y + e.clientY - drag.py; draw(); });
  const stopDrag = () => { drag = null; frame.classList.remove('dragging'); };
  frame.addEventListener('pointerup', stopDrag);
  frame.addEventListener('pointercancel', stopDrag);
  reset.addEventListener('click', () => { if (w) start(); });
  const onKey = (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); } };
  const close = () => { document.removeEventListener('keydown', onKey, true); layer.remove(); URL.revokeObjectURL(url); };
  use.addEventListener('click', () => {
    if (!w) return;
    const canvas = document.createElement('canvas');
    canvas.width = FRAME_OUT;
    canvas.height = FRAME_OUT;
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, FRAME_OUT, FRAME_OUT);
    const k = FRAME_OUT / F;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(img, x * k, y * k, w * scale * k, ht * scale * k);
    canvas.toBlob((out) => { close(); if (out) onDone(out); }, 'image/jpeg', 0.92);
  });
  img.addEventListener('load', start);
  img.addEventListener('error', () => { close(); toast(t('error.photo_invalid'), { error: true }); });
  document.addEventListener('keydown', onKey, true);
  document.body.append(layer);
  img.src = url;
}

// ----------------------------------------------------------------- camera

// The laptop's camera, as in the members program: a live picture, "Hacer
// foto", then "Usar foto" or "Repetir". It opens over the product form,
// which keeps what was typed. Chrome asks once for the camera.
function openCamera(onPhoto) {
  const video = h('video', { autoplay: true, playsinline: true, muted: true });
  const canvas = h('canvas', { hidden: true });
  let stream = null;
  let shot = null;
  const shoot = h('button', { class: 'btn primary', type: 'button' }, t('camera.take'));
  const again = h('button', { class: 'btn', type: 'button', hidden: true }, t('camera.again'));
  const layer = h('div', { class: 'cam-layer' },
    h('div', { class: 'cam-box' },
      h('h2', null, t('camera.title')),
      h('div', { class: 'camera' }, video, canvas),
      h('div', { class: 'form-actions' },
        h('button', { class: 'btn', type: 'button', onclick: () => close() }, t('app.cancel')), again, shoot)));
  const onKey = (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); } };
  const close = () => {
    if (stream) stream.getTracks().forEach((track) => track.stop());
    document.removeEventListener('keydown', onKey, true);
    layer.remove();
  };
  shoot.addEventListener('click', () => {
    if (shot) { const blob = shot; close(); onPhoto(blob); return; }
    if (!video.videoWidth) return;
    canvas.width = video.videoWidth;
    canvas.height = video.videoHeight;
    canvas.getContext('2d').drawImage(video, 0, 0);
    canvas.toBlob((blob) => {
      shot = blob;
      video.hidden = true;
      canvas.hidden = false;
      again.hidden = false;
      shoot.textContent = t('camera.use');
    }, 'image/jpeg', 0.92);
  });
  again.addEventListener('click', () => {
    shot = null;
    canvas.hidden = true;
    video.hidden = false;
    again.hidden = true;
    shoot.textContent = t('camera.take');
  });
  document.addEventListener('keydown', onKey, true);
  document.body.append(layer);
  if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) { close(); toast(t('camera.error', { error: '—' }), { error: true }); return; }
  navigator.mediaDevices.getUserMedia({ video: { width: { ideal: 1280 }, height: { ideal: 720 } }, audio: false })
    .then((s) => { stream = s; if (!layer.isConnected) close(); else video.srcObject = s; })
    .catch((err) => { close(); toast(t('camera.error', { error: err.message || err.name }), { error: true }); });
}

// ------------------------------------------------------------- product form

// Products are added and changed only by the administrator: ask for the
// password first, then open the form with it.
function askAdmin(then, text) {
  const pass = secretInput('pass-input', t('admin.admin_password'));
  const ok = h('button', { class: 'btn primary', type: 'button' }, t('admin.enter'));
  const layer = h('div', { class: 'cam-layer' },
    h('div', { class: 'cam-box ret-box' },
      h('h2', null, t('form.admin_title')),
      h('p', { class: 'muted' }, text || t('form.admin_text')),
      pass,
      h('div', { class: 'form-actions' }, h('button', { class: 'btn', type: 'button', onclick: () => close() }, t('app.cancel')), ok)));
  const onKey = (ev) => {
    if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); close(); }
    else if (ev.key === 'Enter' && document.activeElement === pass) { ev.preventDefault(); ok.click(); }
  };
  const close = () => { document.removeEventListener('keydown', onKey, true); layer.remove(); };
  ok.addEventListener('click', async () => {
    try {
      await api('POST', '/api/admin/sellers', { admin: pass.value });
      const admin = pass.value;
      close();
      then(admin);
    } catch (err) { pass.value = ''; pass.classList.add('invalid'); pass.focus(); showError(err); }
  });
  document.addEventListener('keydown', onKey, true);
  document.body.append(layer);
  setTimeout(() => pass.focus(), 0);
}

function openForm(p, admin) {
  const editing = Boolean(p);
  // Every change of a product carries the administrator password.
  const adm = (method, url, body, raw) => api(method, url, body, raw, { 'X-Admin-Password': encodeURIComponent(admin || '') });
  let photoFile = null;
  let photoRemoved = false;
  const name = h('input', { type: 'text', value: editing ? p.name : '', maxlength: '80' });
  const price = h('input', { type: 'text', inputmode: 'decimal', value: editing ? amountText(p.price_cents) : '', placeholder: '0,00' });
  const supplier = h('input', { type: 'text', value: editing ? p.supplier : '', list: 'supplierList', placeholder: t('form.supplier_hint') });
  const stock = h('input', { type: 'number', inputmode: 'numeric', value: editing ? String(p.stock) : '', placeholder: '0' });
  const photoBox = h('div', { class: 'photo-box' });
  const preview = () => ({ id: editing ? p.id : 0, name: name.value || '?', photo_version: editing && !photoRemoved ? p.photo_version : 0 });
  const drawPhoto = () => {
    let pic;
    if (photoFile) {
      pic = h('div', { class: 'pic' }, h('img', { src: URL.createObjectURL(photoFile), alt: '' }));
    } else {
      const look = preview();
      pic = picture(look);
      if (!look.photo_version) pic.classList.add('none');
    }
    pic.addEventListener('click', pickPhoto);
    const hasPhoto = photoFile || (editing && p.photo_version && !photoRemoved);
    photoBox.replaceChildren(pic, h('div', { class: 'photo-btns' },
      h('button', { class: 'link', type: 'button', onclick: pickPhoto }, t(hasPhoto ? 'form.photo_change' : 'form.photo_pick')),
      h('button', { class: 'link', type: 'button', onclick: () => openCamera((blob) => openCropper(blob, setPhoto)) }, t('camera.open')),
      hasPhoto ? h('button', { class: 'link', type: 'button', onclick: adjustPhoto }, t('crop.adjust')) : null,
      hasPhoto ? h('button', { class: 'link', type: 'button', onclick: () => { photoFile = null; photoRemoved = true; drawPhoto(); } }, t('form.photo_remove')) : null));
  };
  const setPhoto = (blob) => { photoFile = blob; photoRemoved = false; drawPhoto(); };
  // Fit again the photo the product has (or the one just chosen).
  const adjustPhoto = async () => {
    if (photoFile) { openCropper(photoFile, setPhoto); return; }
    try {
      const res = await fetch('/api/products/' + p.id + '/photo?v=' + p.photo_version);
      if (!res.ok) throw new Error(t('error.photo_invalid'));
      openCropper(await res.blob(), setPhoto);
    } catch (err) { showError(err); }
  };
  const pickPhoto = () => {
    const input = $('photoFile');
    input.value = '';
    input.onchange = () => { if (input.files[0]) openCropper(input.files[0], setPhoto); };
    input.click();
  };
  name.addEventListener('input', () => { if (!photoFile) drawPhoto(); });
  drawPhoto();

  const save = async () => {
    const cents = parseMoney(price.value);
    price.classList.toggle('invalid', cents === null);
    name.classList.toggle('invalid', !name.value.trim());
    if (cents === null || !name.value.trim()) return;
    const body = { name: name.value, price_cents: cents, supplier: supplier.value, stock: stock.value === '' ? (editing ? null : 0) : Math.round(Number(stock.value)) };
    try {
      const res = editing ? await adm('PUT', '/api/products/' + p.id, body) : await adm('POST', '/api/products', body);
      const id = res.product.id;
      if (!editing && !S.fresh.includes(id)) S.fresh.push(id);
      if (photoFile) await adm('POST', '/api/products/' + id + '/photo', undefined, photoFile);
      else if (photoRemoved) await adm('DELETE', '/api/products/' + id + '/photo');
      closeModal();
      await loadCatalog();
      toast(t('form.saved'));
    } catch (err) { showError(err); }
  };
  const remove = async () => {
    if (!(await confirmBox(t('form.remove'), t('form.remove_text', { name: p.name }), t('form.remove')))) { openForm(p, admin); return; }
    try {
      await adm('DELETE', '/api/products/' + p.id);
      await loadCatalog();
      toast(t('form.removed'));
    } catch (err) { showError(err); }
  };
  const field = (label, input) => h('label', { class: 'field' }, t(label), input);
  const form = h('form', { class: 'form', onsubmit: (e) => { e.preventDefault(); save(); } },
    h('h2', null, t(editing ? 'form.edit_title' : 'form.new_title')),
    photoBox,
    h('div', { class: 'fields' },
      field('form.name', name),
      field('form.price', price),
      field('form.supplier', supplier),
      h('datalist', { id: 'supplierList' }, S.suppliers.map((s) => h('option', { value: s }))),
      field('form.stock', stock)),
    h('div', { class: 'form-actions' },
      editing ? h('button', { class: 'btn danger', type: 'button', onclick: remove }, t('form.remove')) : null,
      h('button', { class: 'btn', type: 'button', onclick: closeModal }, t('app.cancel')),
      h('button', { class: 'btn primary', type: 'submit' }, t('form.save'))));
  openModal(form);
  setTimeout(() => name.focus(), 0);
}

// ------------------------------------------------------------------ start

async function start() {
  S.boot = await api('GET', '/api/bootstrap');
  S.dict = S.boot.dict || {};
  document.documentElement.lang = S.boot.language || 'es';
  moneyFormat = new Intl.NumberFormat('es-ES', { style: 'currency', currency: S.boot.currency || 'EUR', useGrouping: 'always' });
  // The window's title bar: club, version and developer.
  document.title = S.boot.club_name + ' v' + S.boot.version + ' [' + t('app.credit') + ']';
  $('clubName').textContent = S.boot.club_name;
  $('demoBadge').hidden = !S.boot.demo;
  $('demoBadge').textContent = t('app.demo');
  $('search').placeholder = t('shop.search');
  $('addBtn').title = t('shop.add');
  $('addBtn').setAttribute('aria-label', t('shop.add'));
  $('addBtn').addEventListener('click', () => askAdmin((admin) => openForm(null, admin)));
  $('statsBtn').textContent = t('stats.open');
  $('statsBtn').addEventListener('click', openStats);
  $('stockValue').addEventListener('click', toggleStockValue);
  $('adminBtn').textContent = t('admin.open');
  $('adminBtn').addEventListener('click', openAdmin);
  $('todaySales').addEventListener('click', openStats);
  $('search').addEventListener('input', (e) => { S.query = e.target.value; renderCatalog(); });
  $('search').addEventListener('keydown', (e) => {
    // Enter on a search with one product opens it.
    if (e.key === 'Enter') { const list = visible(); if (list.length === 1) openProduct(list[0].id); }
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { if (S.modal) closeModal(); else if (S.query) { S.query = ''; $('search').value = ''; renderCatalog(); } }
    else if (e.key === '/' && !S.modal && document.activeElement !== $('search')) { e.preventDefault(); $('search').focus(); }
  });
  await loadCatalog();
  // Today's sales change on other days too: refresh quietly.
  setInterval(() => { if (!S.modal) loadCatalog().catch(() => {}); }, 60000);
}

window.addEventListener('DOMContentLoaded', () => {
  start().catch((err) => { $('catalog').textContent = String(err.message || err); });
});
