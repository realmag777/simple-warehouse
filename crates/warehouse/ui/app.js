'use strict';

/* Almacén, simple catalogue. One screen: the products as tiles, like a shop,
 * a search on top and a green + to add a product. A tile opens the product:
 * choose how many, then "Vender" or "Consumo propio" (taken by the family or
 * staff: out of stock without a sale). Every action can be undone from the
 * message that confirms it. */

const S = { boot: null, dict: {}, products: [], suppliers: [], today: null, query: '', modal: null };
const $ = (id) => document.getElementById(id);

function t(key, args) {
  let text = Object.prototype.hasOwnProperty.call(S.dict, key) ? S.dict[key] : key;
  if (args) for (const [name, value] of Object.entries(args)) text = text.split('{' + name + '}').join(String(value));
  return text;
}

function h(tag, props, ...children) {
  const el = document.createElement(tag);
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
const normalize = (text) => String(text || '').toLowerCase().normalize('NFD').replace(/\p{M}/gu, '');

async function api(method, url, body, raw) {
  const options = { method, headers: {} };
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
  el.replaceChildren(h('span', null, text), action ? h('button', { type: 'button', onclick: () => { hideToast(); action.run(); } }, action.label) : null);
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

function visible() {
  const tokens = normalize(S.query).split(/\s+/).filter(Boolean);
  if (!tokens.length) return S.products;
  return S.products.filter((p) => {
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
}

async function loadCatalog() {
  const data = await api('GET', '/api/catalog');
  S.products = data.products;
  S.suppliers = data.suppliers;
  S.today = data.today;
  renderCatalog();
  renderToday();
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
  const sell = h('button', { class: 'big sell', type: 'button', onclick: () => act(p, 'sale', units) });
  const setUnits = (value) => {
    units = Math.max(1, Math.min(99, value));
    n.textContent = String(units);
    sell.textContent = t('card.sell', { m: money(units * p.price_cents) });
  };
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
      sell,
      h('button', { class: 'big own', type: 'button', onclick: () => act(p, 'own_use', units) }, t('card.own_use')),
      h('div', { class: 'hint' }, t('card.own_use_hint')),
      h('button', { class: 'link', type: 'button', onclick: () => openForm(p) }, t('card.edit')))));
  setTimeout(() => sell.focus(), 0);
}

async function act(p, kind, units) {
  try {
    const moved = await api('POST', '/api/products/' + p.id + '/take', { kind, units });
    closeModal();
    await loadCatalog();
    const text = kind === 'sale'
      ? t('done.sale', { n: units, name: p.name, m: money(units * p.price_cents) })
      : t('done.own_use', { n: units, name: p.name });
    toast(text, { action: { label: t('done.undo'), run: () => undo(moved.id) } });
  } catch (err) { showError(err); }
}

async function undo(movementId) {
  try {
    await api('POST', '/api/movements/' + movementId + '/undo');
    await loadCatalog();
    toast(t('done.undone'));
  } catch (err) { showError(err); }
}

// ------------------------------------------------------------- product form

function openForm(p) {
  const editing = Boolean(p);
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
      hasPhoto ? h('button', { class: 'link', type: 'button', onclick: () => { photoFile = null; photoRemoved = true; drawPhoto(); } }, t('form.photo_remove')) : null));
  };
  const pickPhoto = () => {
    const input = $('photoFile');
    input.value = '';
    input.onchange = () => { if (input.files[0]) { photoFile = input.files[0]; photoRemoved = false; drawPhoto(); } };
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
      const res = editing ? await api('PUT', '/api/products/' + p.id, body) : await api('POST', '/api/products', body);
      const id = res.product.id;
      if (photoFile) await api('POST', '/api/products/' + id + '/photo', undefined, photoFile);
      else if (photoRemoved) await api('DELETE', '/api/products/' + id + '/photo');
      closeModal();
      await loadCatalog();
      toast(t('form.saved'));
    } catch (err) { showError(err); }
  };
  const remove = async () => {
    if (!(await confirmBox(t('form.remove'), t('form.remove_text', { name: p.name }), t('form.remove')))) { openForm(p); return; }
    try {
      await api('DELETE', '/api/products/' + p.id);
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
  document.title = t('app.title') + ' · ' + S.boot.club_name;
  $('clubName').textContent = S.boot.club_name;
  $('demoBadge').hidden = !S.boot.demo;
  $('demoBadge').textContent = t('app.demo');
  $('search').placeholder = t('shop.search');
  $('addBtn').title = t('shop.add');
  $('addBtn').setAttribute('aria-label', t('shop.add'));
  $('addBtn').addEventListener('click', () => openForm(null));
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
