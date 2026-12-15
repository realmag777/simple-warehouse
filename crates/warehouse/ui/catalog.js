'use strict';

/* Products and suppliers: the lists of the left column and their cards. */

const nameCompare = new Intl.Collator('es', { sensitivity: 'base', numeric: true });
const CAT = { categories: [], suppliers: [], stock: {} };

async function loadCatalog() {
  const data = await api('GET', '/api/catalog');
  CAT.categories = data.categories;
  CAT.suppliers = data.suppliers;
  CAT.stock = data.stock;
}
STARTUP.push(loadCatalog);

// ------------------------------------------------------------ form helpers

function input(key, type, extra) {
  return h('input', Object.assign({ type: type || 'text', dataset: { k: key }, autocomplete: 'off', spellcheck: 'false' }, extra || {}));
}

function fld(labelKey, ...controls) {
  const id = 'f_' + labelKey.replace(/\W/g, '_');
  const first = controls[0];
  if (first && first.nodeType && !first.id && /^(INPUT|SELECT|TEXTAREA)$/.test(first.tagName)) first.id = id;
  return h('div', { class: 'fld' }, h('label', { for: id, title: t(labelKey) }, t(labelKey)), h('div', { class: 'ctl' }, controls));
}

function checkbox(key, labelKey) {
  return h('label', { class: 'check' }, h('input', { type: 'checkbox', dataset: { k: key } }), t(labelKey));
}

function selectEl(key, options) {
  return h('select', { dataset: { k: key } }, options.map(([value, label]) => h('option', { value }, label)));
}

// Fields marked data-k are filled from and read into a plain object. Money
// fields carry data-money and are typed as "12,50".
function fillForm(form, data) {
  for (const el of form.querySelectorAll('[data-k]')) {
    const key = el.dataset.k;
    const value = data[key];
    if (el.type === 'checkbox') el.checked = Boolean(value);
    else if (el.dataset.money !== undefined) el.value = amountText(value || 0);
    else el.value = value === null || value === undefined ? '' : String(value);
  }
}

function readForm(form) {
  const out = {};
  for (const el of form.querySelectorAll('[data-k]')) {
    const key = el.dataset.k;
    if (el.type === 'checkbox') out[key] = el.checked;
    else out[key] = el.value;
  }
  return out;
}

function markInvalid(form, key) {
  const el = form.querySelector('[data-k="' + key + '"]');
  if (el) { el.classList.add('invalid'); el.focus(); el.addEventListener('input', () => el.classList.remove('invalid'), { once: true }); }
}

// Ask what to do with unsaved changes: 'save', 'discard' or null (stay).
function askUnsaved() {
  return new Promise((resolve) => {
    openModal({
      title: t('card.unsaved_title'),
      body: h('p', null, t('card.unsaved_text')),
      buttons: [
        { label: t('app.cancel'), value: null },
        { label: t('card.discard'), value: 'discard', danger: true },
        { label: t('app.save'), value: 'save', primary: true },
      ],
      onClose: (result) => resolve(result || null),
    });
  });
}

// A card screen with a form: dirty tracking, Ctrl+S, the leave guard.
function cardPane(def) {
  return {
    render: def.render,
    dirty: (pane) => Boolean(pane.form && pane.form.isConnected && JSON.stringify(readForm(pane.form)) !== pane.snapshot),
    async leave(pane) {
      if (!this.dirty(pane)) return true;
      const choice = await askUnsaved();
      if (choice === 'discard') return true;
      if (choice === 'save') return def.save(pane, true);
      return false;
    },
    save: def.save,
  };
}

function updateDirty(pane) {
  const badge = $('cardDirty');
  if (badge && pane.form) badge.hidden = JSON.stringify(readForm(pane.form)) === pane.snapshot;
}

document.addEventListener('keydown', (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
    event.preventDefault();
    if (!S.modals.length && S.pane && PANES[S.pane.kind] && PANES[S.pane.kind].save) PANES[S.pane.kind].save(S.pane);
  }
});

// The history of changes of a card, from the audit log.
function auditModal(title, entries) {
  const show = (key, v) => {
    if (v === null || v === undefined || v === '') return '—';
    if (typeof v === 'boolean') return v ? t('app.yes') : t('app.no');
    if (/_cents$/.test(key) && typeof v === 'number') return money(v);
    return String(v);
  };
  const describe = (entry) => {
    const before = entry.before || {};
    const after = entry.after || {};
    const keys = Array.from(new Set(Object.keys(before).concat(Object.keys(after))));
    if (entry.action !== 'update' || !keys.length) return t('audit.' + entry.action);
    return keys.map((k) => t('f.' + k) + ': ' + show(k, before[k]) + ' → ' + show(k, after[k])).join(' · ');
  };
  openModal({
    title,
    wide: true,
    body: entries.length
      ? h('div', { class: 'scroll' }, h('table', { class: 'tbl' },
        h('thead', null, h('tr', null, h('th', null, t('audit.when')), h('th', null, t('audit.what')))),
        h('tbody', null, entries.map((e) => h('tr', null, h('td', { class: 'nowrap' }, formatDate(e.at)), h('td', null, describe(e)))))))
      : h('p', null, t('audit.none')),
    buttons: [{ label: t('app.close'), value: null }],
  });
}

// ---------------------------------------------------------------- products

const LEVEL_DOT = { ok: 'ok', low: 'gracia', out: 'blocked', off: 'baja' };

function productTitle(p) {
  return p.variant ? p.name + ' · ' + p.variant : p.name;
}

function initialsOf(text) {
  const words = String(text || '').trim().split(/\s+/).filter(Boolean);
  return ((words[0] || '')[0] || '').concat((words[1] || '')[0] || '').toUpperCase();
}

function stockText(n) {
  return t('product.stock_short', { n: qtyText(n) });
}

registerView('products', {
  async load() {
    const data = await api('GET', '/api/products');
    for (const p of data.products) {
      p._name = normalize([p.name, p.variant, p.brand].join(' '));
      p._supplier = normalize(p.supplier || '');
    }
    return data.products;
  },
  searchModes: [['name', 'search.by_name'], ['ean', 'search.by_ean'], ['sku', 'search.by_sku'], ['supplier', 'search.by_supplier']],
  sorts: [['name', 'sort.name'], ['stock', 'sort.stock'], ['price', 'sort.price'], ['category', 'sort.category'], ['location', 'sort.location']],
  filters: ['all', 'active', 'low', 'out', 'expiring', 'idle', 'inactive'],
  defaultFilter: 'active',
  match(p, filter, hasQuery) {
    const category = S.productCategory || '';
    if (category && String(p.category_id || '') !== category && !hasQuery) return false;
    switch (filter) {
      case 'active': return p.active;
      case 'low': return p.active && p.level === 'low';
      case 'out': return p.active && p.level === 'out';
      case 'expiring': return p.expiring > 0;
      case 'idle': return p.active && Boolean(p.idle);
      case 'inactive': return !p.active;
      default: return true;
    }
  },
  searchMatch(p, mode, q, tokens) {
    switch (mode) {
      case 'ean': return p.ean.includes(q.replace(/\s/g, ''));
      case 'sku': return normalize(p.sku).includes(normalize(q));
      case 'supplier': return tokens.every((token) => p._supplier.includes(token));
      default: return tokens.every((token) => p._name.includes(token));
    }
  },
  compare(sort) {
    const byName = (a, b) => nameCompare.compare(a.name, b.name) || nameCompare.compare(a.variant, b.variant) || a.id - b.id;
    switch (sort) {
      case 'stock': return (a, b) => a.stock - b.stock || byName(a, b);
      case 'price': return (a, b) => b.price_cents - a.price_cents || byName(a, b);
      case 'category': return (a, b) => nameCompare.compare(a.category || '~', b.category || '~') || byName(a, b);
      case 'location': return (a, b) => nameCompare.compare(a.location || '~', b.location || '~') || byName(a, b);
      default: return byName;
    }
  },
  row(p) {
    return {
      photo: p.photo_version > 0 ? '/api/products/' + p.id + '/photo?v=' + p.photo_version : null,
      initials: initialsOf(p.name),
      dot: LEVEL_DOT[p.level],
      name: productTitle(p),
      sub: [stockText(p.stock), p.brand, p.category, p.location].filter(Boolean).join(' · '),
      right: money(p.price_cents),
      dim: !p.active,
      title: t('level.' + p.level),
    };
  },
  open: (id) => showPane({ kind: 'product', view: 'products', id }),
  create: () => newProduct({}),
  newLabel: 'list.new_products',
  extra() {
    const select = h('select', { class: 'cat-filter', title: t('product.category_filter') },
      h('option', { value: '' }, t('product.all_categories')),
      CAT.categories.map((c) => h('option', { value: String(c.id) }, c.name)));
    select.value = S.productCategory || '';
    select.addEventListener('change', () => {
      S.productCategory = select.value;
      renderChips();
      renderList(true);
    });
    return select;
  },
  // A scanner typed a code into the search box: open that product, or offer
  // to create it with the code.
  async onScan(code) {
    $('search').value = '';
    $('search').dispatchEvent(new Event('input'));
    try {
      const res = await api('GET', '/api/products/by-code/' + encodeURIComponent(code));
      showPane({ kind: 'product', view: 'products', id: res.id });
    } catch (err) {
      const yes = await confirmModal(t('scan.unknown_title'), t('scan.unknown_text', { code }), t('list.new_products'));
      if (yes) newProduct({ ean: code });
    }
  },
});

function newProduct(prefill) {
  showView('products');
  return showPane({ kind: 'product', view: 'products', id: 0, prefill });
}

function blankProduct(prefill) {
  return Object.assign({
    id: 0, sku: '', ean: '', name: '', brand: '', variant: '', category_id: null, supplier_id: null,
    cost_cents: 0, price_cents: 0, min_stock: CAT.stock.default_min_stock || 0, target_stock: 0,
    location: '', notes: '', active: true, avg_cost_cents: 0, photo_version: 0,
  }, prefill || {});
}

// Margin from the average cost (or the purchase price while there are no
// movements) and the PVP: euros per unit and the share of the PVP.
function marginOf(costCents, priceCents) {
  const euros = priceCents - costCents;
  const share = priceCents > 0 ? (euros / priceCents) * 100 : null;
  return { euros, share };
}

function svgBox() {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('fill', 'currentColor');
  path.setAttribute('d', 'M12 2 3 6.5v11L12 22l9-4.5v-11zm0 2.2 6.6 3.3L12 10.8 5.4 7.5zM5 9.1l6 3v7.6l-6-3zm8 10.6v-7.6l6-3v7.6z');
  svg.append(path);
  return svg;
}

function productForm(p, view) {
  const isNew = !p.id;
  const categories = [['', t('product.no_category')]].concat(CAT.categories.map((c) => [String(c.id), c.name]));
  const suppliers = [['', t('product.no_supplier')]].concat(
    CAT.suppliers.filter((s) => s.active || s.id === p.supplier_id).map((s) => [String(s.id), s.name]));
  const st = view.stock || { stock: 0 };
  const level = isNew ? null : (view.level || 'ok');

  const photoBtn = h('button', { class: 'photo', type: 'button', id: 'photoBtn', title: t(isNew ? 'photo.save_first' : 'photo.change'), disabled: isNew },
    p.photo_version > 0 ? null : svgBox());
  if (p.photo_version > 0) photoBtn.style.backgroundImage = 'url(/api/products/' + p.id + '/photo?v=' + p.photo_version + ')';
  photoBtn.addEventListener('click', (e) => { e.stopPropagation(); photoMenu(p, photoBtn); });

  const head = h('div', { class: 'card-head' },
    h('div', { class: 'photo-wrap' }, photoBtn),
    h('div', { class: 'card-title' },
      h('h1', null, isNew ? t('product.new_title') : productTitle(p)),
      h('div', { class: 'meta' },
        isNew ? null : h('span', { class: 'badge ' + ({ ok: 'ok', low: 'warn', out: 'blocked', off: 'baja' }[level]) }, t('level.' + level)),
        isNew ? null : h('span', { class: 'muted' }, p.sku + (p.ean ? ' · ' + p.ean : '')),
        h('span', { class: 'badge dirty', id: 'cardDirty', hidden: true }, t('card.unsaved')))),
    h('div', { class: 'card-actions' },
      isNew || !window.printLabels ? null : h('button', { class: 'btn', type: 'button', onclick: () => window.printLabels([p.id]) }, t('labels.one')),
      isNew ? null : h('button', { class: 'btn', type: 'button', onclick: () => duplicateProduct(p.id) }, t('product.duplicate')),
      isNew ? null : h('button', { class: 'btn', type: 'button', onclick: () => auditModal(t('card.history_of', { name: productTitle(p) }), view.audit) }, t('card.history')),
      !isNew && !view.has_movements ? h('button', { class: 'btn danger', type: 'button', onclick: () => deleteProduct(p) }, t('app.delete')) : null,
      h('button', { class: 'btn primary', type: 'button', onclick: () => PANES.product.save(S.pane) }, t('app.save'))));

  const colProduct = h('div', { class: 'group' },
    h('h2', null, t('product.group_product')),
    fld('f.name', input('name')),
    fld('f.brand', input('brand')),
    fld('f.variant', input('variant', 'text', { placeholder: t('product.variant_hint') })),
    fld('f.category_id', selectEl('category_id', categories)),
    fld('f.ean', input('ean', 'text', { inputmode: 'numeric', placeholder: t('product.ean_hint') })),
    fld('f.sku', input('sku', 'text', { placeholder: t('product.sku_hint') })),
    fld('f.location', input('location', 'text', { placeholder: t('product.location_hint') })));

  const marginBox = h('input', { type: 'text', readonly: true, tabindex: '-1', id: 'marginBox' });
  const moneyInput = (key) => h('input', { type: 'text', inputmode: 'decimal', class: 'money', autocomplete: 'off', dataset: { k: key, money: '' } });
  const colPrice = h('div', { class: 'group' },
    h('h2', null, t('product.group_price')),
    fld('f.supplier_id', selectEl('supplier_id', suppliers)),
    fld('f.cost_cents', moneyInput('cost_cents'), h('span', { class: 'unit' }, '€')),
    fld('f.price_cents', moneyInput('price_cents'), h('span', { class: 'unit' }, '€')),
    fld('f.avg_cost_cents', h('input', { type: 'text', readonly: true, tabindex: '-1', class: 'money', value: amountText(isNew ? 0 : p.avg_cost_cents) }), h('span', { class: 'unit' }, '€')),
    fld('product.margin', marginBox),
    fld('f.min_stock', input('min_stock', 'number', { min: '0', step: '1', class: 'narrow' })),
    fld('f.target_stock', input('target_stock', 'number', { min: '0', step: '1', class: 'narrow' }), h('span', { class: 'unit' }, t('product.target_hint'))));

  const colStock = h('div', { class: 'group' },
    h('h2', null, t('product.group_stock')),
    h('div', { class: 'stock-big' },
      h('div', null, h('div', { class: 'k' }, t('product.stock_now')), h('div', { class: 'v ' + (level || '') }, isNew ? '—' : qtyText(st.stock))),
      h('div', null, h('div', { class: 'k' }, t('product.stock_value')), h('div', { class: 'v small' }, isNew ? '—' : money(st.value_cents || 0)))),
    h('div', { class: 'fld' }, h('span'), h('div', { class: 'ctl' }, checkbox('active', 'f.active'))),
    h('h2', { class: 'sub' }, h('label', { for: 'f_notes' }, t('f.notes'))),
    h('textarea', { class: 'notes', id: 'f_notes', dataset: { k: 'notes' }, spellcheck: 'false' }));

  const form = h('form', { class: 'card wl', onsubmit: (e) => e.preventDefault() },
    head, h('div', { class: 'cols' }, colProduct, colPrice, colStock), movesPanel(view, isNew));
  return { form, marginBox };
}

// Movements of the product, newest first (from stage 2 on).
function movesPanel(view, isNew) {
  const moves = (view.stock && view.stock.moves) || [];
  const body = isNew || !moves.length
    ? h('p', { class: 'muted pad' }, t('product.no_moves'))
    : h('div', { class: 'scroll moves' }, h('table', { class: 'tbl' },
      h('thead', null, h('tr', null,
        h('th', null, t('moves.date')), h('th', null, t('moves.document')), h('th', null, t('moves.party')),
        h('th', { class: 'num' }, t('moves.qty')), h('th', { class: 'num' }, t('moves.unit')), h('th', { class: 'num' }, t('moves.after')))),
      h('tbody', null, moves.map((m) => h('tr', { class: 'click', onclick: () => openDocument(m.document_id) },
        h('td', { class: 'nowrap' }, formatDate(m.date)),
        h('td', null, h('span', { class: 'kind-tag ' + m.kind }, t('kind.' + m.kind)), ' ', m.number, m.cancelled ? h('span', { class: 'muted' }, ' · ' + t('doc.cancelled')) : null),
        h('td', null, m.party || ''),
        h('td', { class: 'num ' + (m.qty < 0 ? 'neg' : 'pos') }, (m.qty > 0 ? '+' : '') + qtyText(m.qty)),
        h('td', { class: 'num' }, money(m.unit_cents)),
        h('td', { class: 'num' }, qtyText(m.after)))))));
  return h('div', { class: 'panel moves-panel' }, h('h2', null, t('product.moves')), body);
}

function openDocument(id) {
  if (window.showDocument) window.showDocument(id);
}

function photoMenu(p, anchor) {
  document.querySelectorAll('.photo-menu').forEach((m) => m.remove());
  const close = () => { menu.remove(); document.removeEventListener('click', close); };
  const menu = h('div', { class: 'photo-menu' },
    h('button', { type: 'button', onclick: () => { close(); $('photoFile').onchange = (e) => uploadPhoto(p.id, e); $('photoFile').click(); } }, t('photo.upload')),
    p.photo_version > 0 ? h('button', { type: 'button', onclick: () => { close(); removePhoto(p.id); } }, t('photo.remove')) : null);
  anchor.parentElement.append(menu);
  setTimeout(() => document.addEventListener('click', close), 0);
}

async function uploadPhoto(id, event) {
  const file = event.target.files[0];
  event.target.value = '';
  if (!file) return;
  try {
    await api('POST', '/api/products/' + id + '/photo', undefined, file);
    toastOk(t('photo.saved'));
    await reloadList('products');
    renderPane();
  } catch (err) { showError(err); }
}

async function removePhoto(id) {
  try {
    await api('DELETE', '/api/products/' + id + '/photo');
    await reloadList('products');
    renderPane();
  } catch (err) { showError(err); }
}

async function duplicateProduct(id) {
  if (!(await PANES.product.leave(S.pane))) return;
  try {
    const res = await api('POST', '/api/products/' + id + '/duplicate');
    toastOk(t('product.duplicated'));
    await reloadList('products');
    S.pane = null;
    showPane({ kind: 'product', view: 'products', id: res.id });
  } catch (err) { showError(err); }
}

async function deleteProduct(p) {
  const yes = await confirmModal(t('product.delete_title'), t('product.delete_text', { name: productTitle(p) }), t('app.delete'));
  if (!yes) return;
  try {
    await api('DELETE', '/api/products/' + p.id);
    toastOk(t('product.deleted'));
    S.pane = null;
    await reloadList('products');
    renderPane();
  } catch (err) { showError(err); }
}

function collectProduct(form) {
  const raw = readForm(form);
  if (!raw.name.trim()) { markInvalid(form, 'name'); throw new Error(t('error.name_empty')); }
  const cost = parseMoney(raw.cost_cents);
  if (cost === null || cost < 0) { markInvalid(form, 'cost_cents'); throw new Error(t('error.amount_invalid')); }
  const price = parseMoney(raw.price_cents);
  if (price === null || price < 0) { markInvalid(form, 'price_cents'); throw new Error(t('error.amount_invalid')); }
  const int = (text) => (text === '' ? 0 : Math.max(0, Math.round(Number(text) || 0)));
  return {
    sku: raw.sku, ean: raw.ean, name: raw.name, brand: raw.brand, variant: raw.variant,
    category_id: raw.category_id ? Number(raw.category_id) : null,
    supplier_id: raw.supplier_id ? Number(raw.supplier_id) : null,
    cost_cents: cost, price_cents: price, min_stock: int(raw.min_stock), target_stock: int(raw.target_stock),
    location: raw.location, notes: raw.notes, active: raw.active,
  };
}

registerPane('product', cardPane({
  async render(pane, el) {
    let p;
    let view = {};
    if (pane.id) {
      view = await api('GET', '/api/products/' + pane.id);
      p = view.product;
      const item = S.lists.products.items.find((x) => x.id === pane.id);
      view.level = item ? item.level : 'ok';
    } else {
      p = blankProduct(pane.prefill);
    }
    const { form, marginBox } = productForm(p, view);
    setChildren(el, form);
    fillForm(form, Object.assign({}, p, {
      category_id: p.category_id ? String(p.category_id) : '',
      supplier_id: p.supplier_id ? String(p.supplier_id) : '',
      target_stock: p.target_stock ? p.target_stock : '',
    }));
    const showMargin = () => {
      const raw = readForm(form);
      const price = parseMoney(raw.price_cents) || 0;
      const cost = view.has_movements ? p.avg_cost_cents : (parseMoney(raw.cost_cents) || 0);
      const m = marginOf(cost, price);
      marginBox.value = amountText(m.euros) + ' € · ' + pct(m.share);
      marginBox.classList.toggle('bad', m.euros < 0);
    };
    showMargin();
    pane.form = form;
    pane.snapshot = JSON.stringify(readForm(form));
    form.addEventListener('input', () => { showMargin(); updateDirty(pane); });
    form.addEventListener('change', () => updateDirty(pane));
    if (!pane.id) form.querySelector('[data-k="name"]').focus();
  },
  // Returns true when saved (used by the leave guard).
  async save(pane, leaving) {
    if (!pane.form) return true;
    let body;
    try { body = collectProduct(pane.form); } catch (err) { showError(err); return false; }
    try {
      const res = pane.id
        ? await api('PUT', '/api/products/' + pane.id, body)
        : await api('POST', '/api/products', body);
      toastOk(pane.id ? t('product.saved') : t('product.created'));
      // The supplier list counts products.
      await reloadList('suppliers');
      await reloadList('products');
      if (!leaving) {
        pane.id = res.id;
        renderPane();
        drawRows(true);
      }
      return true;
    } catch (err) {
      showError(err);
      if (err.message === t('error.ean_taken') || err.message === t('error.ean_invalid')) markInvalid(pane.form, 'ean');
      if (err.message === t('error.sku_taken')) markInvalid(pane.form, 'sku');
      return false;
    }
  },
}));

// --------------------------------------------------------------- suppliers

registerView('suppliers', {
  async load() {
    const data = await api('GET', '/api/suppliers');
    for (const s of data.suppliers) s._name = normalize([s.name, s.contact, s.nif].join(' '));
    return data.suppliers;
  },
  searchModes: [['name', 'search.by_name'], ['phone', 'search.by_phone']],
  sorts: [['name', 'sort.name'], ['products', 'sort.products']],
  filters: ['all', 'active', 'inactive'],
  defaultFilter: 'active',
  match(s, filter) {
    if (filter === 'active') return s.active;
    if (filter === 'inactive') return !s.active;
    return true;
  },
  searchMatch(s, mode, q, tokens) {
    if (mode === 'phone') {
      const digits = q.replace(/\D/g, '');
      return digits.length > 0 && (s.phone || '').replace(/\D/g, '').includes(digits);
    }
    return tokens.every((token) => s._name.includes(token));
  },
  compare(sort) {
    const byName = (a, b) => nameCompare.compare(a.name, b.name) || a.id - b.id;
    if (sort === 'products') return (a, b) => b.products - a.products || byName(a, b);
    return byName;
  },
  row(s) {
    return {
      initials: initialsOf(s.name),
      avatarClass: 'sup',
      name: s.name,
      sub: [s.phone, t('supplier.products_n', { n: s.products })].filter(Boolean).join(' · '),
      dim: !s.active,
    };
  },
  open: (id) => showPane({ kind: 'supplier', view: 'suppliers', id }),
  create: () => showPane({ kind: 'supplier', view: 'suppliers', id: 0 }),
  newLabel: 'list.new_suppliers',
});

function blankSupplier() {
  return {
    id: 0, name: '', nif: '', contact: '', phone: '', email: '', web: '', address: '', payment_terms: '',
    delivery_days: '', notes: '', active: true,
  };
}

// Money spent with the supplier: receipts, by month and by year.
function purchasesPanel(view) {
  const pur = view.purchases || { receipts: [], months: [], years: [] };
  const months = pur.months || [];
  const max = Math.max(1, ...months.map((m) => m.total_cents));
  const bars = months.length
    ? h('div', { class: 'mini-bars' }, months.map((m) => h('div', { class: 'mini-bar', title: m.label + ': ' + money(m.total_cents) },
      h('div', { class: 'bar-box' }, h('i', { style: 'height:' + Math.round((m.total_cents / max) * 100) + '%' })), h('span', null, m.label))))
    : null;
  const years = (pur.years || []).map((y) => h('span', { class: 'year-total' }, y.year + ': ', h('b', null, money(y.total_cents))));
  const receipts = (pur.receipts || []).length
    ? h('div', { class: 'scroll short' }, h('table', { class: 'tbl' },
      h('tbody', null, pur.receipts.map((r) => h('tr', { class: 'click', onclick: () => openDocument(r.id) },
        h('td', { class: 'nowrap' }, formatDate(r.date)), h('td', null, r.number), h('td', { class: 'muted' }, r.supplier_doc || ''),
        h('td', { class: 'num' }, money(r.total_cents)))))))
    : h('p', { class: 'muted pad' }, t('supplier.no_receipts'));
  return h('div', { class: 'panel' }, h('h2', null, t('supplier.purchases')), years.length ? h('div', { class: 'year-totals' }, years) : null, bars, receipts);
}

function supplierProductsPanel(view) {
  const list = view.products || [];
  return h('div', { class: 'panel' }, h('h2', null, t('supplier.products_title', { n: list.length })),
    list.length
      ? h('div', { class: 'scroll short' }, h('table', { class: 'tbl' }, h('tbody', null, list.map((p) =>
        h('tr', { class: 'click' + (p.active ? '' : ' dim'), onclick: () => { showView('products'); showPane({ kind: 'product', view: 'products', id: p.id }); } },
          h('td', null, productTitle(p)), h('td', { class: 'muted' }, p.sku),
          h('td', { class: 'num' }, money(p.cost_cents)), h('td', { class: 'num' }, money(p.price_cents)))))))
      : h('p', { class: 'muted pad' }, t('supplier.no_products')));
}

registerPane('supplier', cardPane({
  async render(pane, el) {
    let s;
    let view = {};
    if (pane.id) {
      view = await api('GET', '/api/suppliers/' + pane.id);
      s = view.supplier;
    } else {
      s = blankSupplier();
    }
    const isNew = !s.id;
    const head = h('div', { class: 'card-head' },
      h('span', { class: 'avatar sup big' }, initialsOf(s.name) || '·'),
      h('div', { class: 'card-title' },
        h('h1', null, isNew ? t('supplier.new_title') : s.name),
        h('div', { class: 'meta' },
          !isNew && !s.active ? h('span', { class: 'badge baja' }, t('supplier.inactive')) : null,
          !isNew && s.nif ? h('span', { class: 'muted' }, s.nif) : null,
          h('span', { class: 'badge dirty', id: 'cardDirty', hidden: true }, t('card.unsaved')))),
      h('div', { class: 'card-actions' },
        isNew ? null : h('button', { class: 'btn', type: 'button', onclick: () => auditModal(t('card.history_of', { name: s.name }), view.audit) }, t('card.history')),
        h('button', { class: 'btn primary', type: 'button', onclick: () => PANES.supplier.save(S.pane) }, t('app.save'))));
    const form = h('form', { class: 'card wl', onsubmit: (e) => e.preventDefault() },
      head,
      h('div', { class: 'cols' },
        h('div', { class: 'group' }, h('h2', null, t('supplier.group_data')),
          fld('f.name', input('name')), fld('f.nif', input('nif')), fld('f.contact', input('contact')),
          fld('f.phone', input('phone', 'tel')), fld('f.email', input('email', 'email')), fld('f.web', input('web'))),
        h('div', { class: 'group' }, h('h2', null, t('supplier.group_terms')),
          fld('f.address', input('address')), fld('f.payment_terms', input('payment_terms', 'text', { placeholder: t('supplier.terms_hint') })),
          fld('f.delivery_days', input('delivery_days', 'text', { placeholder: t('supplier.delivery_hint') })),
          h('div', { class: 'fld' }, h('span'), h('div', { class: 'ctl' }, checkbox('active', 'f.active')))),
        h('div', { class: 'group' }, h('h2', null, h('label', { for: 'f_snotes' }, t('f.notes'))),
          h('textarea', { class: 'notes', id: 'f_snotes', dataset: { k: 'notes' }, spellcheck: 'false' }))),
      isNew ? null : h('div', { class: 'two-panels' }, supplierProductsPanel(view), purchasesPanel(view)));
    setChildren(el, form);
    fillForm(form, s);
    pane.form = form;
    pane.snapshot = JSON.stringify(readForm(form));
    form.addEventListener('input', () => updateDirty(pane));
    form.addEventListener('change', () => updateDirty(pane));
    if (isNew) form.querySelector('[data-k="name"]').focus();
  },
  async save(pane, leaving) {
    if (!pane.form) return true;
    const body = readForm(pane.form);
    if (!body.name.trim()) { markInvalid(pane.form, 'name'); showError(t('error.name_empty')); return false; }
    try {
      const res = pane.id ? await api('PUT', '/api/suppliers/' + pane.id, body) : await api('POST', '/api/suppliers', body);
      toastOk(pane.id ? t('supplier.saved') : t('supplier.created'));
      await loadCatalog();
      await reloadList('suppliers');
      if (!leaving) { pane.id = res.id; renderPane(); drawRows(true); }
      return true;
    } catch (err) {
      showError(err);
      if (err.message === t('error.email_invalid')) markInvalid(pane.form, 'email');
      return false;
    }
  },
}));

// Placeholder list until documents exist (stage 2).
if (!VIEWS.documents) {
  registerView('documents', {
    load: async () => [],
    searchModes: [['number', 'search.by_number']],
    sorts: [['date', 'sort.newest']],
    filters: ['all'],
    match: () => true,
    searchMatch: () => true,
    compare: () => (a, b) => b.id - a.id,
    row: (d) => ({ name: d.number }),
    open: () => {},
    create: () => {},
    newLabel: 'list.new_documents',
  });
}
