'use strict';

/* Lots and expiry dates in the editors and on the product card, the stock
 * count (inventario / recuento) and orders to suppliers ("Pedir"). */

// ------------------------------------------------------------------- lots

// Receipt lines: lot code and expiry date. Adjustment lines ("caducado"):
// the lot the units come from.
window.lotCells = function lotCells(line, pane) {
  if (pane.doc === 'receipt') {
    const lot = h('input', { type: 'text', class: 'lot', value: line.lot || '', placeholder: t('lines.lot') });
    lot.addEventListener('input', () => { line.lot = lot.value; persist(pane); });
    const expiry = h('input', { type: 'date', value: line.expiry || '' });
    expiry.addEventListener('change', () => { line.expiry = expiry.value; persist(pane); });
    // The lot code is for the complete mode; the expiry date stays in both.
    return [h('td', { class: 'full-only' }, lot), h('td', null, expiry)];
  }
  if (pane.doc === 'adjustment') {
    const lots = (pane.lots && pane.lots[line.product_id]) || [];
    const select = h('select', { class: 'lot-select' },
      h('option', { value: '' }, t('lots.oldest_first')),
      lots.map((l) => h('option', { value: String(l.id) }, (l.lot || '—') + (l.expiry ? ' · ' + formatDate(l.expiry) : '') + ' · ' + t('lots.left', { n: l.qty_left }))));
    select.value = line.lot_id ? String(line.lot_id) : '';
    select.addEventListener('change', () => { line.lot_id = select.value ? Number(select.value) : null; persist(pane); });
    if (!pane.lots || !pane.lots[line.product_id]) loadLots(pane, line.product_id);
    return [h('td', { colspan: '2' }, select)];
  }
  return [];
};

async function loadLots(pane, productId) {
  pane.lots = pane.lots || {};
  if (pane.lots[productId]) return;
  pane.lots[productId] = [];
  try {
    const res = await api('GET', '/api/products/' + productId + '/lots');
    pane.lots[productId] = res.lots;
    if (res.lots.length && S.pane === pane) renderPane();
  } catch (err) { showError(err); }
}

// Adjustments show the lot column only for "caducado"; receipts always.
EDITORS.adjustment.lotsWhen = (data) => data.reason === 'caducado' && data.direction !== 'in';

// The lots of a product on its card, oldest expiry first.
window.lotsPanel = function lotsPanel(stock) {
  const lots = (stock && stock.lots) || [];
  if (!lots.length) return null;
  const until = shiftDay(S.boot.today, CAT.stock.expiring_days || 30);
  return h('div', { class: 'panel lots-panel' },
    h('h2', null, t('lots.title')),
    h('div', { class: 'lot-chips' }, lots.map((l) => h('span', {
      class: 'lot-chip' + (l.expiry && l.expiry <= S.boot.today ? ' expired' : l.expiry && l.expiry <= until ? ' soon' : ''),
      title: t('lots.in', { n: l.qty_in }),
    }, h('b', null, l.lot || t('lots.no_code')), ' · ', l.expiry ? formatDate(l.expiry) : t('lots.no_date'), ' · ', t('lots.left', { n: l.qty_left })))));
};

// --------------------------------------------------------------- orders

EDITORS.order = { title: 'edit.order', supplier: true, cost: 'cost' };
NEW_DOCS.push({ kind: 'order', key: 'newdoc.order', open: () => openEditor('order') });

// An open order becomes a receipt when the goods arrive: the lines come
// pre-filled; saving the receipt closes the order.
DOC_ACTIONS.push({
  key: 'order.receive',
  primary: true,
  show: (doc) => doc.kind === 'order' && doc.status === 'open',
  run: (doc) => openEditor('receipt', null, {
    supplier_id: doc.supplier_id, date: S.boot.today, supplier_doc: '', reason: '', notes: '', order_id: doc.id,
    lines: doc.lines.map((l) => ({ product_id: l.product_id, qty: l.qty, unit_cost_cents: l.unit_cost_cents, lot: '', expiry: '' })),
  }),
});

registerPane('proposal', {
  async render(pane, el) {
    const data = await api('GET', '/api/orders/proposal');
    if (S.pane !== pane) return;
    pane.groups = data.groups;
    const groups = data.groups.map((g, gi) => {
      const supplier = g.supplier_id ? null : h('select', { class: 'sup-select' }, h('option', { value: '' }, t('edit.choose_supplier')),
        CAT.suppliers.filter((s) => s.active).map((s) => h('option', { value: String(s.id) }, s.name)));
      const rows = g.lines.map((l) => {
        l.include = l.include !== false;
        const check = h('input', { type: 'checkbox', checked: l.include });
        check.addEventListener('change', () => { l.include = check.checked; });
        const qty = h('input', { type: 'number', class: 'qty', min: '1', value: String(l.qty) });
        qty.addEventListener('input', () => { l.qty = Math.max(1, Math.round(Number(qty.value) || 1)); });
        return h('tr', null,
          h('td', null, check),
          h('td', null, l.variant ? l.name + ' · ' + l.variant : l.name, h('div', { class: 'muted small' }, l.sku)),
          h('td', { class: 'num ' + (l.stock <= 0 ? 'neg' : '') }, qtyText(l.stock)),
          h('td', { class: 'num' }, qtyText(l.min_stock)),
          h('td', { class: 'num' }, qtyText(l.target)),
          h('td', { class: 'num' }, qty),
          h('td', { class: 'num' }, money(l.cost_cents)));
      });
      return h('div', { class: 'panel proposal-group' },
        h('div', { class: 'proposal-head' },
          h('h2', null, g.supplier || t('order.no_supplier')), supplier, h('span', { class: 'grow' }),
          h('button', { class: 'btn primary', type: 'button', onclick: () => createOrder(g, supplier) }, t('order.create'))),
        h('table', { class: 'tbl' },
          h('thead', null, h('tr', null, h('th'), h('th', null, t('lines.product')), h('th', { class: 'num' }, t('order.stock')),
            h('th', { class: 'num' }, t('order.min')), h('th', { class: 'num' }, t('order.target')), h('th', { class: 'num' }, t('order.qty')), h('th', { class: 'num' }, t('lines.cost')))),
          h('tbody', null, rows)));
    });
    setChildren(el, h('div', { class: 'card' },
      h('div', { class: 'card-head' },
        h('span', { class: 'avatar doc big order' }, 'P'),
        h('div', { class: 'card-title' }, h('h1', null, t('order.proposal_title')), h('div', { class: 'meta' }, h('span', { class: 'muted' }, t('order.proposal_help')))),
        h('div', { class: 'card-actions' }, h('button', { class: 'btn', type: 'button', onclick: () => openEditor('order') }, t('order.empty_order')))),
      groups.length ? groups : h('div', { class: 'panel' }, h('p', { class: 'muted pad big-hint' }, t('order.nothing')))));
  },
});

async function createOrder(group, supplierSelect) {
  const supplier = group.supplier_id || (supplierSelect && supplierSelect.value ? Number(supplierSelect.value) : null);
  if (!supplier) { toast(t('error.supplier_required'), true); return; }
  const lines = group.lines.filter((l) => l.include).map((l) => ({ product_id: l.product_id, qty: l.qty, unit_cost_cents: l.cost_cents }));
  if (!lines.length) { toast(t('error.no_lines'), true); return; }
  try {
    const res = await api('POST', '/api/documents', { kind: 'order', date: S.boot.today, supplier_id: supplier, lines });
    toastOk(t('order.created', { n: res.number }));
    await afterDocumentSaved(res.id);
  } catch (err) { showError(err); }
}

function openProposal() {
  showView('documents');
  return showPane({ kind: 'proposal', view: 'documents', id: null });
}

// ------------------------------------------------------------- stock count

const COUNT_KEY = 'almacen.count';

function loadCount() {
  try { return JSON.parse(localStorage.getItem(COUNT_KEY) || 'null') || { scope: 'all', value: '', counted: {} }; } catch { return { scope: 'all', value: '', counted: {} }; }
}

function keepCount(state) {
  try { localStorage.setItem(COUNT_KEY, JSON.stringify(state)); } catch { /* private mode */ }
}

function countProducts(state) {
  return S.lists.products.items
    .filter((p) => p.active || p.stock !== 0)
    .filter((p) => {
      if (state.scope === 'location') return (p.location || '') === state.value;
      if (state.scope === 'category') return String(p.category_id || '') === state.value;
      return true;
    })
    .sort((a, b) => nameCompare.compare(a.location || '~', b.location || '~') || nameCompare.compare(a.name, b.name) || nameCompare.compare(a.variant, b.variant));
}

function scopeTitle(state) {
  if (state.scope === 'location') return t('count.location') + ' ' + (state.value || t('count.no_location'));
  if (state.scope === 'category') {
    const c = CAT.categories.find((x) => String(x.id) === state.value);
    return t('count.category') + ' ' + (c ? c.name : t('product.no_category_short'));
  }
  return t('count.all');
}

registerPane('count', {
  render(pane, el) {
    const state = pane.state;
    const locations = Array.from(new Set(S.lists.products.items.map((p) => p.location || ''))).sort((a, b) => nameCompare.compare(a, b));
    const scope = h('select', null,
      h('option', { value: 'all' }, t('count.all')),
      h('option', { value: 'location' }, t('count.by_location')),
      h('option', { value: 'category' }, t('count.by_category')));
    scope.value = state.scope;
    const value = state.scope === 'location'
      ? h('select', null, locations.map((l) => h('option', { value: l }, l || t('count.no_location'))))
      : state.scope === 'category'
        ? h('select', null, CAT.categories.map((c) => h('option', { value: String(c.id) }, c.name)), h('option', { value: '' }, t('product.no_category_short')))
        : null;
    if (value) {
      if (!Array.from(value.options).some((o) => o.value === state.value)) state.value = value.options.length ? value.options[0].value : '';
      value.value = state.value;
      value.addEventListener('change', () => { state.value = value.value; keepCount(state); renderPane(); });
    }
    scope.addEventListener('change', () => { state.scope = scope.value; state.value = ''; keepCount(state); renderPane(); });
    const products = countProducts(state);
    pane.products = products;
    let typed = 0;
    let differ = 0;
    const rows = products.map((p) => {
      const has = Object.prototype.hasOwnProperty.call(state.counted, p.id);
      const field = h('input', { type: 'number', class: 'qty', min: '0', value: has ? String(state.counted[p.id]) : '' });
      const diff = h('td', { class: 'num' });
      const show = () => {
        const v = field.value === '' ? null : Math.max(0, Math.round(Number(field.value) || 0));
        if (v === null) { diff.textContent = ''; diff.className = 'num'; return; }
        const d = v - p.stock;
        diff.textContent = d === 0 ? '✓' : (d > 0 ? '+' : '') + qtyText(d);
        diff.className = 'num ' + (d < 0 ? 'neg' : d > 0 ? 'pos' : 'okc');
      };
      field.addEventListener('input', () => {
        if (field.value === '') delete state.counted[p.id]; else state.counted[p.id] = Math.max(0, Math.round(Number(field.value) || 0));
        keepCount(state);
        show();
        updateSummary();
      });
      field.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' || e.key === 'ArrowDown') { e.preventDefault(); const next = field.closest('tr').nextElementSibling; if (next) next.querySelector('input').focus(); }
        if (e.key === 'ArrowUp') { e.preventDefault(); const prev = field.closest('tr').previousElementSibling; if (prev) prev.querySelector('input').focus(); }
      });
      show();
      if (has) { typed += 1; if (state.counted[p.id] !== p.stock) differ += 1; }
      return h('tr', null,
        h('td', null, productTitle(p), h('div', { class: 'muted small' }, p.sku)),
        h('td', { class: 'muted' }, p.location || ''),
        h('td', { class: 'num' }, qtyText(p.stock)),
        h('td', { class: 'num' }, field),
        diff);
    });
    const summary = h('span', { class: 'muted' });
    function updateSummary() {
      const ids = products.map((p) => p.id);
      const done = ids.filter((id) => Object.prototype.hasOwnProperty.call(state.counted, id));
      const wrong = done.filter((id) => state.counted[id] !== products.find((p) => p.id === id).stock);
      summary.textContent = t('count.summary', { done: done.length, all: ids.length, wrong: wrong.length });
    }
    updateSummary();
    setChildren(el, h('div', { class: 'card count-pane' },
      h('div', { class: 'card-head' },
        h('span', { class: 'avatar doc big count' }, 'I'),
        h('div', { class: 'card-title' }, h('h1', null, t('count.title')), h('div', { class: 'meta' }, summary)),
        h('div', { class: 'card-actions' },
          h('button', { class: 'btn', type: 'button', onclick: () => download('/api/print/count.pdf', 'recuento-' + S.boot.today + '.pdf', { title: scopeTitle(state), ids: products.map((p) => p.id) }).catch(showError) }, t('count.sheet')),
          h('button', { class: 'btn', type: 'button', onclick: () => clearCount(pane) }, t('count.clear')),
          h('button', { class: 'btn primary', type: 'button', onclick: () => confirmCount(pane) }, t('count.confirm')))),
      h('div', { class: 'panel editor-head' }, h('label', { class: 'mini' }, t('count.scope'), scope, value), h('span', { class: 'set-help', style: 'margin:0' }, t('count.help'))),
      h('div', { class: 'panel' }, products.length
        ? h('div', { class: 'scroll count-scroll' }, h('table', { class: 'tbl' },
          h('thead', null, h('tr', null, h('th', null, t('lines.product')), h('th', null, t('f.location')), h('th', { class: 'num' }, t('count.system')), h('th', { class: 'num' }, t('count.counted')), h('th', { class: 'num' }, t('count.diff')))),
          h('tbody', null, rows)))
        : h('p', { class: 'muted pad' }, t('list.none_match')))));
    void typed; void differ;
  },
  leave: async () => true,
});

async function clearCount(pane) {
  const yes = await confirmModal(t('count.clear'), t('count.clear_text'), t('count.clear'));
  if (!yes) return;
  pane.state.counted = {};
  keepCount(pane.state);
  renderPane();
}

async function confirmCount(pane) {
  const state = pane.state;
  const items = pane.products
    .filter((p) => Object.prototype.hasOwnProperty.call(state.counted, p.id))
    .map((p) => ({ product_id: p.id, counted: state.counted[p.id] }));
  if (!items.length) { toast(t('count.nothing_typed'), true); return; }
  const yes = await confirmModal(t('count.confirm'), t('count.confirm_text', { n: items.length }), t('count.confirm'));
  if (!yes) return;
  try {
    const res = await api('POST', '/api/counts', { scope: scopeTitle(state), items });
    for (const item of items) delete state.counted[item.product_id];
    keepCount(state);
    if (!res.saved) {
      toastOk(t('count.no_diff'));
      await reloadList('products');
      renderPane();
      return;
    }
    toastOk(t('count.saved', { n: res.saved.number }));
    await afterDocumentSaved(res.saved.id);
  } catch (err) { showError(err); }
}

function openCount() {
  showView('products');
  return showPane({ kind: 'count', view: 'products', id: null, state: loadCount() });
}

NEW_DOCS.push({ kind: 'count', key: 'newdoc.count', open: () => openCount() });

// Top bar: "Pedir".
STARTUP.push(async () => {
  const btn = $('orderBtn');
  btn.textContent = t('top.order');
  btn.title = t('order.proposal_help');
  btn.hidden = false;
  btn.addEventListener('click', () => openProposal());
});
