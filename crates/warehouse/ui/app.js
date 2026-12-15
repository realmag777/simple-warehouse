'use strict';

/* ======================================================================
 * Almacén interface. Plain JavaScript, no libraries, works offline.
 * This file: helpers, API, modals, top bar, the left list (products,
 * suppliers, documents) and keyboard. Other files register their screens:
 * catalog.js (product and supplier cards), docs.js (receipts, adjustments,
 * documents), sale.js (the counter), stats.js, settings.js.
 * ====================================================================== */

const S = {
  boot: null,
  dict: {},
  view: 'products', // which list the left column shows
  lists: {}, // per view: { items, filter, sort, searchBy, query, cursor }
  visible: [],
  overview: null,
  pane: null, // what the right pane shows: { kind, id, ... }
  statsOpen: false,
  modals: [],
};

// ---------------------------------------------------------------- helpers

function t(key, args) {
  // Singular form when the count is exactly one ("1 unidad", not "1 unidades").
  if (args && (String(args.n) === '1' || String(args.units) === '1') && Object.prototype.hasOwnProperty.call(S.dict, key + '_one')) key += '_one';
  let text = Object.prototype.hasOwnProperty.call(S.dict, key) ? S.dict[key] : key;
  if (args) {
    for (const name of Object.keys(args)) text = text.split('{' + name + '}').join(String(args[name]));
  }
  return text;
}

// Build a DOM element: h('div', {class: 'x', onclick: fn}, child, 'text').
function h(tag, props, ...children) {
  const el = document.createElement(tag);
  if (props) {
    for (const key of Object.keys(props)) {
      const value = props[key];
      if (value === null || value === undefined || value === false) continue;
      if (key === 'class') el.className = value;
      else if (key === 'text') el.textContent = value;
      else if (key === 'dataset') Object.assign(el.dataset, value);
      else if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
      else if (key === 'value') el.value = value;
      else if (key === 'checked') el.checked = Boolean(value);
      else el.setAttribute(key, value === true ? '' : value);
    }
  }
  for (const child of children.flat(Infinity)) {
    if (child === null || child === undefined || child === false) continue;
    el.append(child.nodeType ? child : document.createTextNode(String(child)));
  }
  return el;
}

const $ = (id) => document.getElementById(id);

// Replace the children of an element. Like h(): arrays are flattened and
// null / undefined / false are skipped.
function setChildren(el, ...children) {
  el.replaceChildren(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
}

let moneyFormat = null;
let moneyFormatShort = null;
function money(cents) {
  return moneyFormat.format((cents || 0) / 100);
}
function moneyShort(cents) {
  return moneyFormatShort.format(Math.round((cents || 0) / 100));
}
// "35", "35,5", "35.50" -> cents; empty -> 0; invalid -> null.
function parseMoney(text) {
  const clean = String(text).trim().replace(/[€\s]/g, '').replace(',', '.');
  if (clean === '') return 0;
  if (!/^-?\d{1,6}(\.\d{0,2})?$/.test(clean)) return null;
  return Math.round(parseFloat(clean) * 100);
}
// Cents as typed in a field: "12,5", "12,50" -> "12,50".
function amountText(cents) {
  if (cents === null || cents === undefined) return '';
  return (cents / 100).toFixed(2).replace('.', ',');
}
function pct(value) {
  if (value === null || value === undefined || !isFinite(value)) return '—';
  return value.toFixed(1).replace('.', ',') + ' %';
}
function qtyText(n) {
  return new Intl.NumberFormat('es-ES').format(n || 0);
}

function normalize(text) {
  return String(text || '').toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
}

function formatDate(iso) {
  if (!iso) return '';
  const [y, m, d] = iso.slice(0, 10).split('-');
  return d + '/' + m + '/' + y + (iso.length > 10 ? ' ' + iso.slice(11, 16) : '');
}

function isoDay(date) {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return y + '-' + m + '-' + d;
}

function shiftDay(iso, days) {
  const date = new Date(iso + 'T12:00:00');
  date.setDate(date.getDate() + days);
  return isoDay(date);
}

let toastTimer = null;
function toast(text, isError) {
  const el = $('toast');
  el.textContent = text;
  el.className = 'toast' + (isError ? ' error' : '');
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, isError ? 6000 : 2200);
}

// A green message for a change that went through.
function toastOk(text) {
  const el = $('toast');
  el.textContent = '✓ ' + text;
  el.className = 'toast ok';
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, 3500);
}

// -------------------------------------------------------------------- API

async function api(method, url, body, raw) {
  const options = { method, headers: {} };
  if (raw) {
    options.body = raw;
    options.headers['Content-Type'] = raw.type || 'application/octet-stream';
  } else if (body !== undefined) {
    options.headers['Content-Type'] = 'application/json';
    options.body = JSON.stringify(body);
  }
  let response;
  try {
    response = await fetch(url, options);
  } catch (err) {
    throw new Error(t('app.connection_lost'));
  }
  const data = await response.json().catch(() => ({}));
  // An error text may be a dictionary key (see ApiError on the server).
  if (!response.ok) throw new Error(data.error ? t(data.error) : 'HTTP ' + response.status);
  return data;
}

function showError(err) {
  toast(String((err && err.message) || err), true);
}

// Fetch a file the server makes (PDF, CSV) and hand it to the browser as a
// download. `body` makes it a POST with JSON.
async function download(url, fileName, body) {
  const response = await fetch(url, body === undefined ? {} : {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
  });
  if (!response.ok) {
    const data = await response.json().catch(() => ({}));
    throw new Error(data.error ? t(data.error) : 'HTTP ' + response.status);
  }
  const link = h('a', { href: URL.createObjectURL(await response.blob()), download: fileName });
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(link.href), 30000);
}

// ----------------------------------------------------------------- modals

function openModal({ title, body, buttons, wide, onClose, cls }) {
  const back = h('div', { class: 'modal-back' });
  const close = (result) => {
    back.remove();
    S.modals = S.modals.filter((m) => m.back !== back);
    if (onClose) onClose(result);
  };
  const foot = (buttons || []).map((b) =>
    h('button', {
      class: 'btn' + (b.primary ? ' primary' : '') + (b.danger ? ' danger' : ''),
      type: 'button',
      onclick: () => { if (!b.keepOpen) close(b.value); if (b.onclick) b.onclick(close); },
    }, b.label));
  const modal = h('div', { class: 'modal' + (wide ? ' wide' : '') + (cls ? ' ' + cls : ''), role: 'dialog', 'aria-modal': 'true' },
    h('div', { class: 'modal-head' },
      h('h2', null, title),
      h('button', { class: 'modal-x', type: 'button', 'aria-label': t('app.close'), onclick: () => close(null) }, '×')),
    h('div', { class: 'modal-body' }, body),
    foot.length ? h('div', { class: 'modal-foot' }, foot) : null);
  back.append(modal);
  back.addEventListener('mousedown', (e) => { if (e.target === back) close(null); });
  $('modalRoot').append(back);
  S.modals.push({ back, close });
  const focusable = modal.querySelector('.modal-body input, .modal-body select, .modal-body button, .modal-foot .primary, .modal-foot button');
  if (focusable) focusable.focus();
  return close;
}

function confirmModal(title, text, yesLabel) {
  return new Promise((resolve) => {
    openModal({
      title,
      body: h('p', null, text),
      buttons: [
        { label: t('app.cancel'), value: false },
        { label: yesLabel || t('app.ok'), value: true, primary: true },
      ],
      onClose: (result) => resolve(result === true),
    });
  });
}

// Ask for one line of text (a reason, a name). Resolves with the text or null.
function promptModal(title, label, initial, required) {
  return new Promise((resolve) => {
    const field = h('input', { type: 'text', class: 'grow', value: initial || '' });
    let done = false;
    const close = openModal({
      title,
      body: h('div', { class: 'kv' }, h('span', { class: 'k' }, label), field),
      buttons: [
        { label: t('app.cancel'), value: null },
        { label: t('app.ok'), primary: true, keepOpen: true, onclick: (closeIt) => submit(closeIt) },
      ],
      onClose: () => { if (!done) resolve(null); },
    });
    function submit(closeIt) {
      if (required && !field.value.trim()) { toast(t('error.required'), true); field.focus(); return; }
      done = true;
      resolve(field.value.trim());
      closeIt(true);
    }
    field.addEventListener('keydown', (e) => { if (e.key === 'Enter') submit(close); });
    field.focus();
  });
}

// ---------------------------------------------------------------- top bar

// Figures of the top bar (filled once sales exist). A figure with a chip
// opens that list filter.
function renderFigures() {
  const f = S.overview && S.overview.figures;
  const box = $('figures');
  if (!f) { setChildren(box); return; }
  const items = [
    ['top.sales_today', money(f.sales_today_cents), '', null],
    ['top.sales_month', money(f.sales_month_cents), '', null],
    ['top.margin_month', money(f.margin_month_cents), f.margin_month_cents < 0 ? 'bad' : '', null],
    ['top.stock_value', money(f.stock_value_cents), '', null],
    ['top.low_stock', String(f.low_stock), f.low_stock > 0 ? 'bad' : '', 'low'],
  ].filter(([label]) => !S.simple || label === 'top.sales_today' || label === 'top.low_stock');
  setChildren(box, ...items.map(([label, value, cls, chip]) =>
    h('button', {
      class: 'figure ' + cls,
      type: 'button',
      title: t(label),
      onclick: () => {
        if (chip) { showView('products'); setFilter(chip); } else if (window.toggleStats) toggleStats(true);
      },
    }, h('span', { class: 'label' }, t(label)), h('span', { class: 'value' }, value))));
}

// An indicator only shows a state. It becomes a shortcut to its settings
// section when something needs the operator (`action`).
function setIndicator(el, color, text, action) {
  el.className = 'indicator ' + color + (action ? ' action' : '');
  el.textContent = text;
  el.title = text;
}

async function refreshStatus() {
  try {
    const status = await api('GET', '/api/status');
    const backup = status.backup;
    if (backup) setIndicator($('backupIndicator'), backup.color, backup.text, backup.color === 'red' || backup.color === 'orange');
    if (status.update) setIndicator($('updateIndicator'), 'orange', t('update.waiting', { name: status.update }), false);
    else setIndicator($('updateIndicator'), 'grey', '');
  } catch (err) {
    setIndicator($('backupIndicator'), 'red', t('app.connection_lost'));
  }
}

// ------------------------------------------------------------- left list

// Each list (products, suppliers, documents) registers what it shows:
//   load()            -> items (each with a numeric `id`)
//   searchModes       [['name', key], ...]   what the search box looks in
//   sorts             [['name', key], ...]
//   filters           ['all', ...]           chips, with match(item, filter)
//   match(item, filter, hasQuery)
//   searchMatch(item, mode, q, tokens)
//   compare(sort)     -> (a, b) => number
//   row(item)         -> { dot, name, sub, right }
//   open(id), create()
//   newLabel          dictionary key of the main button
//   onScan(code)      optional: a scanner code typed into the search box
const VIEWS = {};
const VIEW_ORDER = ['products', 'suppliers', 'documents'];

function registerView(key, def) {
  VIEWS[key] = def;
  S.lists[key] = { items: [], filter: def.defaultFilter || def.filters[0], sort: def.sorts[0][0], searchBy: def.searchModes[0][0], query: '', cursor: -1, filterBeforeSearch: null };
}

function cur() { return S.lists[S.view]; }
function view() { return VIEWS[S.view]; }

function renderViewSwitch() {
  setChildren($('viewSwitch'), ...VIEW_ORDER.filter((key) => VIEWS[key]).map((key) =>
    h('button', { type: 'button', role: 'tab', class: S.view === key ? 'active' : '', onclick: () => showView(key) }, t('view.' + key))));
}

// Fill the search, sort and chips controls with the active list's options.
function renderControls() {
  const v = view();
  const l = cur();
  setChildren($('searchBy'), ...v.searchModes.map(([value, key]) => h('option', { value }, t(key))));
  $('searchBy').value = l.searchBy;
  setChildren($('sortBy'), ...v.sorts.map(([value, key]) => h('option', { value }, t(key))));
  $('sortBy').value = l.sort;
  $('search').value = l.query;
  $('search').placeholder = t('search.hint_' + S.view + '_' + l.searchBy);
  $('newItem').textContent = t(v.newLabel);
  setChildren($('listExtra'), v.extra ? v.extra() : null);
}

function showView(key) {
  if (!VIEWS[key]) return;
  S.view = key;
  renderViewSwitch();
  renderControls();
  renderChips();
  renderList(true);
  if (!S.pane) renderPane();
}

function computeVisible() {
  const v = view();
  const l = cur();
  const q = l.query.trim();
  const tokens = normalize(q).split(/\s+/).filter(Boolean);
  const list = l.items.filter((item) => {
    if (!v.match(item, l.filter, tokens.length > 0)) return false;
    if (!tokens.length) return true;
    return v.searchMatch(item, l.searchBy, q, tokens);
  });
  list.sort(v.compare(l.sort));
  S.visible = list;
}

// Simple mode shows only the everyday filters of a list.
function viewFilters(v) {
  return S.simple && v.simpleFilters ? v.simpleFilters : v.filters;
}

function renderChips() {
  const v = view();
  const l = cur();
  setChildren($('chips'), ...viewFilters(v).map((f) =>
    h('button', {
      class: 'chip' + (l.filter === f ? ' active' : ''),
      type: 'button',
      role: 'tab',
      onclick: () => setFilter(f),
    }, t('chip.' + S.view + '.' + f), h('span', { class: 'n' }, l.items.filter((item) => v.match(item, f, false)).length))));
}

// The list draws only the rows in view: rows are cheap, but documents of a
// year are many thousands.
const ROW_H = 44; // must match the height of .row in app.css
const ROW_BUFFER = 10; // rows kept drawn above and below the visible part
const LIST_PAD = 4; // top padding of .list

function selectedId() {
  return S.pane && S.pane.view === S.view ? S.pane.id : null;
}

function listRow(item, index) {
  const r = view().row(item);
  return h('div', {
    class: 'row' + (item.id === selectedId() ? ' selected' : '') + (index === cur().cursor ? ' cursor' : '') + (r.dim ? ' is-baja' : ''),
    role: 'option',
    dataset: { id: item.id, index },
    title: r.title || null,
  },
    h('span', { class: 'avatar' + (r.avatarClass ? ' ' + r.avatarClass : '') },
      r.photo ? h('img', { src: r.photo, alt: '', loading: 'lazy', decoding: 'async' }) : (r.initials || ''),
      r.dot ? h('span', { class: 'dot ' + r.dot }) : null),
    h('span', { class: 'who' },
      h('div', { class: 'name' }, r.name || '—'),
      h('div', { class: 'sub' }, r.sub || '')),
    r.right ? h('span', { class: 'right-val' + (r.rightClass ? ' ' + r.rightClass : '') }, r.right) : h('span'));
}

function drawRows(force) {
  const list = $('list');
  const box = list.firstElementChild;
  if (!box || !box.classList.contains('list-rows')) return;
  const first = Math.max(0, Math.floor(list.scrollTop / ROW_H) - ROW_BUFFER);
  const last = Math.min(S.visible.length, Math.ceil((list.scrollTop + list.clientHeight) / ROW_H) + ROW_BUFFER);
  if (!force && box.dataset.first === String(first) && box.dataset.last === String(last)) return;
  box.dataset.first = first;
  box.dataset.last = last;
  box.style.paddingTop = first * ROW_H + 'px';
  const rows = [];
  for (let index = first; index < last; index++) rows.push(listRow(S.visible[index], index));
  setChildren(box, ...rows);
}

// `toTop` starts the list from its beginning (new search or filter).
function renderList(toTop) {
  computeVisible();
  const l = cur();
  const list = $('list');
  if (l.cursor >= S.visible.length) l.cursor = S.visible.length - 1;
  if (!S.visible.length) {
    setChildren(list, h('div', { class: 'list-empty' }, t(l.items.length ? 'list.none_match' : 'list.empty_' + S.view)));
  } else {
    let box = list.firstElementChild;
    if (!box || !box.classList.contains('list-rows')) {
      box = h('div', { class: 'list-rows' });
      setChildren(list, box);
    }
    // One box as tall as the whole list keeps the scroll bar honest.
    box.style.height = S.visible.length * ROW_H + 'px';
    if (toTop) list.scrollTop = 0;
    drawRows(true);
  }
  $('listCount').textContent = t('list.count_' + S.view, { n: S.visible.length });
}

function setFilter(filter) {
  const l = cur();
  l.filter = filter;
  // A filter chosen by hand stays after the search is cleared.
  l.filterBeforeSearch = null;
  l.cursor = -1;
  renderChips();
  renderList(true);
}

function moveCursor(delta) {
  if (!S.visible.length) return;
  const l = cur();
  l.cursor = Math.max(0, Math.min(S.visible.length - 1, l.cursor + delta));
  const list = $('list');
  const top = l.cursor * ROW_H;
  if (top < list.scrollTop) list.scrollTop = top;
  else if (top + ROW_H + LIST_PAD * 2 > list.scrollTop + list.clientHeight) list.scrollTop = top + ROW_H + LIST_PAD * 2 - list.clientHeight;
  drawRows(true);
}

// Reload one list's items (all of them when `key` is empty) and redraw.
async function reloadList(key) {
  const keys = key ? [key] : VIEW_ORDER.filter((k) => VIEWS[k]);
  for (const k of keys) {
    S.lists[k].items = await VIEWS[k].load();
  }
  renderChips();
  renderList();
}

// Overview: top bar figures and indicators.
async function loadOverview() {
  try {
    S.overview = await api('GET', '/api/overview');
  } catch (err) {
    S.overview = null;
  }
  renderFigures();
}

// Save the list as it is on screen (filter and search) as a PDF file.
async function printList() {
  // Products: the list on screen or the valued stock list by category.
  if (S.view === 'products') {
    const choice = await new Promise((resolve) => openModal({
      title: t('list.print'),
      body: h('p', null, t('print.choose')),
      buttons: [
        { label: t('print.stock_valued'), value: 'stock' },
        { label: t('print.labels'), value: 'labels' },
        { label: t('print.this_list'), value: 'list', primary: true },
      ],
      onClose: resolve,
    }));
    if (!choice) return;
    if (choice === 'labels') {
      if (window.printLabels) window.printLabels(S.visible.map((x) => x.id));
      return;
    }
    if (choice === 'stock') {
      try { await download('/api/print/stock.pdf', 'inventario-' + S.boot.today + '.pdf'); } catch (err) { showError(err); }
      return;
    }
  }
  if (!S.visible.length) { toast(t('list.none_match'), true); return; }
  const l = cur();
  const query = l.query.trim();
  const title = t('view.' + S.view) + ' · ' + t('chip.' + S.view + '.' + l.filter) + (query ? ' · «' + query + '»' : '');
  const button = $('printList');
  button.disabled = true;
  try {
    await download('/api/print/list.pdf', S.view + '-' + S.boot.today + '.pdf', { view: S.view, title, ids: S.visible.map((x) => x.id) });
  } catch (err) {
    showError(err);
  }
  button.disabled = false;
}

// ------------------------------------------------------------- right pane

// Screens of the right pane register here: PANES[kind] = { render(pane, el),
// leave() -> Promise<bool> (false keeps the operator on the screen) }.
const PANES = {};

function registerPane(kind, def) {
  PANES[kind] = def;
}

// Show a screen in the right pane. A screen with unsaved work may refuse to
// be left (it asks first).
async function showPane(pane) {
  if (S.pane && PANES[S.pane.kind] && PANES[S.pane.kind].leave) {
    const ok = await PANES[S.pane.kind].leave(S.pane);
    if (!ok) return false;
  }
  if (S.statsOpen && window.toggleStats) toggleStats(false, true);
  S.pane = pane;
  renderPane();
  drawRows(true);
  return true;
}

function renderPane() {
  const el = $('cardPane');
  if (!S.pane || !PANES[S.pane.kind]) {
    renderHome(el);
    return;
  }
  Promise.resolve(PANES[S.pane.kind].render(S.pane, el)).catch(showError);
}

// The start screen: what is done every day, as big buttons.
function renderHome(el) {
  const tile = (cls, letter, label, hint, onclick) => h('button', { class: 'home-tile ' + cls, type: 'button', onclick },
    h('span', { class: 'avatar doc big ' + cls }, letter),
    h('span', { class: 'home-text' }, h('span', { class: 'home-label' }, t(label)), h('span', { class: 'home-hint' }, t(hint))));
  const small = (label, onclick) => h('button', { class: 'btn home-small', type: 'button', onclick }, t(label));
  const create = (key) => () => { showView(key); view().create(); };
  setChildren(el, h('div', { class: 'home' },
    h('div', { class: 'home-tiles' },
      tile('sale', 'V', 'home.sell', 'home.sell_hint', () => window.openSale && openSale()),
      tile('receipt', 'E', 'home.receive', 'home.receive_hint', () => window.openEditor && openEditor('receipt')),
      tile('staff', '☺', 'home.staff', 'home.staff_hint', () => window.openStaff && openStaff())),
    h('div', { class: 'home-row' },
      small('home.find', () => { showView('products'); $('search').focus(); }),
      small('home.new_product', create('products')),
      small('home.new_supplier', create('suppliers')))));
}

// --------------------------------------------------------------- keyboard

function isTyping(target) {
  return target && (/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable);
}

// Global keys; screens can add their own with KEYS[key] = fn.
const KEYS = {};

function onGlobalKey(event) {
  if (event.key === 'Escape') {
    if (S.modals.length) { S.modals[S.modals.length - 1].close(null); return; }
    if (document.activeElement === $('search')) { $('search').blur(); $('list').focus(); }
    return;
  }
  if (S.modals.length) return;
  if (KEYS[event.key]) {
    event.preventDefault();
    KEYS[event.key](event);
    return;
  }
  if (event.key === '/' && !isTyping(event.target)) {
    event.preventDefault();
    $('search').focus();
    $('search').select();
  }
}

function onListKey(event) {
  if (event.key === 'ArrowDown') { event.preventDefault(); moveCursor(1); }
  else if (event.key === 'ArrowUp') { event.preventDefault(); moveCursor(-1); }
  else if (event.key === 'PageDown') { event.preventDefault(); moveCursor(10); }
  else if (event.key === 'PageUp') { event.preventDefault(); moveCursor(-10); }
  else if (event.key === 'Enter') {
    event.preventDefault();
    // A barcode scanner types digits and Enter into the search box.
    const v = view();
    const l = cur();
    if (event.target === $('search') && v.onScan && /^\d{6,14}$/.test(l.query.trim())) {
      v.onScan(l.query.trim());
      return;
    }
    const target = S.visible[l.cursor >= 0 ? l.cursor : 0];
    if (target) v.open(target.id);
  }
}

// ------------------------------------------------------------------ start

async function start() {
  S.boot = await api('GET', '/api/bootstrap');
  S.dict = S.boot.dict || {};
  S.simple = Boolean(S.boot.simple);
  document.body.classList.toggle('simple', S.simple);
  document.documentElement.lang = S.boot.language || 'es';
  moneyFormat = new Intl.NumberFormat('es-ES', { style: 'currency', currency: S.boot.currency || 'EUR', useGrouping: 'always' });
  moneyFormatShort = new Intl.NumberFormat('es-ES', { style: 'currency', currency: S.boot.currency || 'EUR', maximumFractionDigits: 0, useGrouping: 'always' });

  $('clubName').textContent = S.boot.club_name;
  // The window's title bar shows the program, the club and the version.
  document.title = t('app.title') + ' · ' + S.boot.club_name + ' ' + S.boot.version;
  $('demoBadge').hidden = !S.boot.demo;
  $('demoBadge').textContent = t('app.demo');
  for (const el of document.querySelectorAll('[data-t]')) el.textContent = t(el.dataset.t);
  $('settingsBtn').title = t('top.settings');
  $('settingsBtn').setAttribute('aria-label', t('top.settings'));
  $('printList').title = t('list.print');
  $('printList').setAttribute('aria-label', t('list.print'));

  $('searchBy').addEventListener('change', (e) => {
    const l = cur();
    l.searchBy = e.target.value;
    $('search').placeholder = t('search.hint_' + S.view + '_' + l.searchBy);
    l.cursor = l.query ? 0 : -1;
    renderList(true);
    $('search').focus();
  });
  $('sortBy').addEventListener('change', (e) => {
    cur().sort = e.target.value;
    renderList(true);
  });
  $('search').addEventListener('input', (e) => {
    const l = cur();
    const was = l.query.trim();
    l.query = e.target.value;
    const now = l.query.trim();
    // Searching looks through everything, as if "Todos" had been clicked:
    // an item hidden by the filter in use is still found. Clearing the
    // search brings the filter back.
    const all = view().searchFilter || view().filters[0];
    if (now && !was && l.filter !== all) {
      l.filterBeforeSearch = l.filter;
      l.filter = all;
      renderChips();
    } else if (!now && was && l.filterBeforeSearch) {
      l.filter = l.filterBeforeSearch;
      l.filterBeforeSearch = null;
      renderChips();
    }
    l.cursor = l.query ? 0 : -1;
    renderList(true);
  });
  $('list').addEventListener('scroll', () => drawRows());
  window.addEventListener('resize', () => drawRows());
  $('search').addEventListener('keydown', onListKey);
  $('list').addEventListener('keydown', onListKey);
  $('list').addEventListener('click', (e) => {
    const row = e.target.closest('.row');
    if (!row) return;
    cur().cursor = Number(row.dataset.index);
    view().open(Number(row.dataset.id));
  });
  $('newItem').addEventListener('click', () => view().create());
  $('printList').addEventListener('click', printList);
  $('settingsBtn').addEventListener('click', () => openSettings());
  $('backupIndicator').addEventListener('click', (e) => { if (e.currentTarget.classList.contains('action')) openSettings('backup'); });
  document.addEventListener('keydown', onGlobalKey);
  window.addEventListener('beforeunload', (e) => {
    if (S.pane && PANES[S.pane.kind] && PANES[S.pane.kind].dirty && PANES[S.pane.kind].dirty(S.pane)) { e.preventDefault(); e.returnValue = ''; }
  });

  // Screens registered by the other scripts hook in here.
  for (const hook of STARTUP) await hook();

  renderViewSwitch();
  renderControls();
  await reloadList();
  await loadOverview();
  renderPane();
  refreshStatus();

  // Figures and indicators change on their own (a backup, an update): refresh quietly.
  setInterval(() => { loadOverview(); refreshStatus(); }, 60000);
}

// Functions the other scripts add to run once the dictionary is loaded.
const STARTUP = [];

window.addEventListener('DOMContentLoaded', () => {
  start().catch((err) => {
    document.getElementById('cardPane').textContent = String(err.message || err);
  });
});
