'use strict';

/* Documents: the list, the document card, and the line editors of
 * receipts, adjustments and returns to the supplier (sales live in sale.js). */

const KIND_SHORT = { receipt: 'E', sale: 'V', return_sale: 'D', return_supplier: 'DP', adjustment: 'A', count: 'I', order: 'P' };
const REASONS = ['merma', 'caducado', 'consumo', 'regalo', 'otro'];

// Kinds the "Nuevo documento" button offers; later scripts add theirs.
const NEW_DOCS = [
  { kind: 'receipt', key: 'newdoc.receipt', open: () => openEditor('receipt') },
  { kind: 'adjustment', key: 'newdoc.adjustment', open: () => openEditor('adjustment') },
  { kind: 'return_supplier', key: 'newdoc.return_supplier', open: () => openEditor('return_supplier') },
];

function periodRange(period) {
  const today = S.boot.today;
  const [y, m] = today.split('-').map(Number);
  const first = (yy, mm) => yy + '-' + String(mm).padStart(2, '0') + '-01';
  switch (period) {
    case 'today': return [today, today];
    case '7d': return [shiftDay(today, -6), today];
    case '30d': return [shiftDay(today, -29), today];
    case 'month': return [first(y, m), today];
    case 'prev': {
      const pm = m === 1 ? 12 : m - 1;
      const py = m === 1 ? y - 1 : y;
      return [first(py, pm), shiftDay(first(y, m), -1)];
    }
    case 'year': return [y + '-01-01', today];
    case 'custom': return [S.docFrom || '0000-01-01', S.docTo || '9999-12-31'];
    default: return ['0000-01-01', '9999-12-31'];
  }
}

registerView('documents', {
  async load() {
    const data = await api('GET', '/api/documents');
    for (const d of data.documents) d._party = normalize(d.party + ' ' + t('reason.' + d.reason));
    return data.documents;
  },
  searchModes: [['number', 'search.by_number'], ['party', 'search.by_party']],
  sorts: [['newest', 'sort.newest'], ['oldest', 'sort.oldest'], ['total', 'sort.total']],
  filters: ['all', 'sale', 'receipt', 'adjustment', 'returns', 'order'],
  simpleFilters: ['all', 'sale', 'receipt', 'adjustment'],
  match(d, filter, hasQuery) {
    if (!hasQuery) {
      const [from, to] = periodRange(S.docPeriod || '30d');
      if (d.date < from || d.date > to) return false;
    }
    switch (filter) {
      case 'sale': return d.kind === 'sale';
      case 'receipt': return d.kind === 'receipt';
      case 'adjustment': return d.kind === 'adjustment' || d.kind === 'count';
      case 'returns': return d.kind === 'return_sale' || d.kind === 'return_supplier';
      case 'order': return d.kind === 'order';
      default: return true;
    }
  },
  searchMatch(d, mode, q, tokens) {
    if (mode === 'party') return tokens.every((token) => d._party.includes(token));
    const clean = normalize(q).replace(/\s/g, '');
    return normalize(d.display).includes(clean) || normalize(d.display).replace(/^[a-z]+/, '').includes(clean);
  },
  compare(sort) {
    if (sort === 'oldest') return (a, b) => (a.date < b.date ? -1 : a.date > b.date ? 1 : a.id - b.id);
    if (sort === 'total') return (a, b) => Math.abs(b.total_cents) - Math.abs(a.total_cents) || b.id - a.id;
    return (a, b) => (a.date > b.date ? -1 : a.date < b.date ? 1 : b.id - a.id);
  },
  row(d) {
    const party = d.kind === 'adjustment' && d.party ? t('staff.took', { name: d.party }) : d.party || (d.kind === 'adjustment' ? t('reason.' + d.reason) : '');
    const state = d.cancelled_by ? t('doc.cancelled') : d.cancels ? t('doc.reversal') : (d.kind === 'order' ? t('order.status_' + d.status) : '');
    return {
      initials: KIND_SHORT[d.kind],
      avatarClass: 'doc ' + d.kind,
      name: d.display + (party ? ' · ' + party : ''),
      sub: [formatDate(d.date), t('kind.' + d.kind), d.payment ? t('pay.' + d.payment) : '', state].filter(Boolean).join(' · '),
      right: money(d.total_cents),
      rightClass: d.total_cents < 0 ? 'bad' : '',
      dim: Boolean(d.cancelled_by) || d.status === 'cancelled',
    };
  },
  open: (id) => showDocument(id),
  create: () => chooseNewDocument(),
  newLabel: 'list.new_documents',
  extra() {
    const select = h('select', { class: 'cat-filter', title: t('doc.period') },
      ['today', '7d', '30d', 'month', 'prev', 'year', 'all', 'custom'].map((p) => h('option', { value: p }, t('period.' + p))));
    select.value = S.docPeriod || '30d';
    select.addEventListener('change', async () => {
      if (select.value === 'custom') {
        const ok = await chooseRange();
        if (!ok) { select.value = S.docPeriod || '30d'; return; }
      }
      S.docPeriod = select.value;
      renderChips();
      renderList(true);
    });
    return select;
  },
});

// A date range for the document list.
function chooseRange() {
  return new Promise((resolve) => {
    const from = h('input', { type: 'date', value: S.docFrom || shiftDay(S.boot.today, -30) });
    const to = h('input', { type: 'date', value: S.docTo || S.boot.today });
    openModal({
      title: t('period.custom'),
      body: h('div', { class: 'kv' }, h('span', { class: 'k' }, t('period.from')), from, h('span', { class: 'k' }, t('period.to')), to),
      buttons: [{ label: t('app.cancel'), value: false }, { label: t('app.ok'), value: true, primary: true }],
      onClose: (ok) => {
        if (ok) { S.docFrom = from.value; S.docTo = to.value; }
        resolve(Boolean(ok));
      },
    });
  });
}

function chooseNewDocument() {
  const close = openModal({
    title: t('newdoc.title'),
    body: h('div', { class: 'choice-list' }, NEW_DOCS.map((d) =>
      h('button', { class: 'choice', type: 'button', onclick: () => { close(null); d.open(); } },
        h('span', { class: 'avatar doc ' + d.kind }, KIND_SHORT[d.kind]),
        h('span', null, h('b', null, t(d.key)), h('br'), h('span', { class: 'muted' }, t(d.key + '_help')))))),
    buttons: [{ label: t('app.cancel'), value: null }],
  });
}

window.showDocument = function showDocument(id) {
  return showPane({ kind: 'document', view: 'documents', id });
};

async function afterDocumentSaved(id) {
  await Promise.all([reloadList('documents'), reloadList('products')]);
  await loadOverview();
  S.pane = null;
  await showDocument(id);
}

// ----------------------------------------------------------- document card

function docParty(doc) {
  if (['receipt', 'return_supplier', 'order'].includes(doc.kind)) return doc.supplier || '';
  if (['sale', 'return_sale'].includes(doc.kind)) return [doc.customer, doc.customer_ref].filter(Boolean).join(' · ');
  if (doc.kind === 'adjustment') return doc.person ? t('staff.took', { name: doc.person }) : t('reason.' + doc.reason);
  return doc.reason || '';
}

function lineTitle(l) {
  return l.variant ? l.name + ' · ' + l.variant : l.name;
}

registerPane('document', {
  async render(pane, el) {
    const view = await api('GET', '/api/documents/' + pane.id);
    // Another screen was opened while this one loaded.
    if (S.pane !== pane) return;
    const doc = view.document;
    const isSale = doc.kind === 'sale' || doc.kind === 'return_sale';
    const badges = [];
    if (doc.cancelled_by) badges.push(h('a', { class: 'badge blocked link', href: '#', onclick: (e) => { e.preventDefault(); showDocument(doc.cancelled_by); } }, t('doc.cancelled_by', { n: view.cancelled_by_number })));
    if (doc.cancels) badges.push(h('a', { class: 'badge warn link', href: '#', onclick: (e) => { e.preventDefault(); showDocument(doc.cancels); } }, t('doc.cancels', { n: view.cancels_number })));
    if (doc.kind === 'order') badges.push(h('span', { class: 'badge ' + (doc.status === 'open' ? 'ok' : 'baja') }, t('order.status_' + doc.status)));
    if (view.receipt_id) badges.push(h('a', { class: 'badge ok link', href: '#', onclick: (e) => { e.preventDefault(); showDocument(view.receipt_id); } }, t('order.received_in', { n: view.receipt_number })));
    if (doc.order_id) badges.push(h('a', { class: 'badge link', href: '#', onclick: (e) => { e.preventDefault(); showDocument(doc.order_id); } }, t('order.from', { n: view.order_number })));

    const canCancel = !doc.cancelled_by && !doc.cancels && doc.kind !== 'return_sale' && !(doc.kind === 'order' && doc.status !== 'open');
    if (doc.source_id) badges.push(h('a', { class: 'badge warn link', href: '#', onclick: (e) => { e.preventDefault(); showDocument(doc.source_id); } }, t('doc.return_of', { n: view.source_number })));
    for (const r of view.returns || []) badges.push(h('a', { class: 'badge blocked link', href: '#', onclick: (e) => { e.preventDefault(); showDocument(r.id); } }, t('doc.partial_return', { n: r.number })));
    const actions = [
      h('button', { class: 'btn', type: 'button', onclick: () => download('/api/documents/' + doc.id + '/pdf', doc.display + '.pdf').catch(showError) }, t('doc.pdf')),
      h('button', { class: 'btn', type: 'button', onclick: () => printDocument(doc.id) }, t('doc.print')),
      view.audit.length ? h('button', { class: 'btn', type: 'button', onclick: () => auditModal(t('card.history_of', { name: doc.display }), view.audit) }, t('card.history')) : null,
      DOC_ACTIONS.map((a) => a.show(doc, view) ? h('button', { class: 'btn' + (a.primary ? ' primary' : ''), type: 'button', onclick: () => a.run(doc, view) }, t(a.key)) : null),
      view.can_edit ? h('button', { class: 'btn', type: 'button', onclick: () => openEditor(doc.kind, doc) }, t('doc.edit')) : null,
      canCancel ? h('button', { class: 'btn danger', type: 'button', onclick: () => (doc.kind === 'sale' && window.saleReturn ? window.saleReturn(doc) : cancelDocument(doc)) }, t(doc.kind === 'sale' ? 'doc.cancel_sale' : 'doc.cancel')) : null,
    ];

    const head = h('div', { class: 'card-head' },
      h('span', { class: 'avatar doc big ' + doc.kind }, KIND_SHORT[doc.kind]),
      h('div', { class: 'card-title' },
        h('h1', null, t('kind.' + doc.kind) + ' ' + doc.display),
        h('div', { class: 'meta' }, h('span', { class: 'muted' }, [formatDate(doc.date), docParty(doc), doc.supplier_doc ? t('doc.their_doc', { n: doc.supplier_doc }) : '', doc.payment ? t('pay.' + doc.payment) : ''].filter(Boolean).join(' · ')), badges)),
      h('div', { class: 'card-actions' }, actions));

    const rows = doc.lines.map((l) => {
      const units = l.qty;
      if (isSale) {
        const amount = Math.abs(units) * l.unit_price_cents - l.discount_cents;
        return h('tr', { class: 'click', onclick: () => { showView('products'); showPane({ kind: 'product', view: 'products', id: l.product_id }); } },
          h('td', null, lineTitle(l)), h('td', { class: 'muted' }, l.sku),
          h('td', { class: 'num' }, qtyText(Math.abs(units))),
          h('td', { class: 'num' }, money(l.unit_price_cents), l.unit_price_cents !== l.list_price_cents ? h('span', { class: 'muted small' }, ' (' + t('sale.pvp') + ' ' + money(l.list_price_cents) + ')') : null),
          h('td', { class: 'num' }, l.discount_cents ? '−' + money(l.discount_cents) : ''),
          h('td', { class: 'num' }, money(amount)),
          h('td', { class: 'num muted' }, money(amount - Math.abs(units) * l.unit_cost_cents)));
      }
      const shown = doc.kind === 'return_supplier' ? -units : units;
      return h('tr', { class: 'click', onclick: () => { showView('products'); showPane({ kind: 'product', view: 'products', id: l.product_id }); } },
        h('td', null, lineTitle(l), l.lot || l.expiry ? h('span', { class: 'muted small' }, ' · ' + [l.lot, l.expiry ? formatDate(l.expiry) : ''].filter(Boolean).join(' ')) : null),
        h('td', { class: 'muted' }, l.sku),
        h('td', { class: 'num ' + (['adjustment', 'count'].includes(doc.kind) ? (shown < 0 ? 'neg' : 'pos') : '') }, (['adjustment', 'count'].includes(doc.kind) && shown > 0 ? '+' : '') + qtyText(shown)),
        h('td', { class: 'num' }, money(l.unit_cost_cents)),
        h('td', { class: 'num' }, money(shown * l.unit_cost_cents)));
    });
    const headRow = isSale
      ? [t('lines.product'), t('lines.sku'), t('lines.qty'), t('lines.price'), t('lines.discount'), t('lines.amount'), t('lines.margin')]
      : [t('lines.product'), t('lines.sku'), t('lines.qty'), t('lines.cost'), t(['adjustment', 'count'].includes(doc.kind) ? 'lines.value' : 'lines.amount')];
    const units = doc.lines.reduce((sum, l) => sum + Math.abs(l.qty), 0);
    const table = h('div', { class: 'panel doc-lines' },
      h('div', { class: 'scroll doc-scroll' }, h('table', { class: 'tbl' },
        h('thead', null, h('tr', null, headRow.map((x, i) => h('th', { class: i >= 2 ? 'num' : '' }, x)))),
        h('tbody', null, rows))),
      h('div', { class: 'doc-total' },
        h('span', null, t('doc.units', { n: qtyText(units) })),
        doc.discount_cents ? h('span', null, t('doc.discount_total', { m: money(Math.abs(doc.discount_cents)) })) : null,
        h('b', null, t('doc.total') + ' ' + money(doc.total_cents))),
      doc.notes ? h('p', { class: 'doc-notes' }, doc.notes) : null);
    setChildren(el, h('div', { class: 'card' }, head, table));
  },
});

// Extra buttons other scripts put on the document card (order → receipt).
const DOC_ACTIONS = [];

async function printDocument(id) {
  try {
    const res = await api('POST', '/api/documents/' + id + '/print');
    toastOk(t('doc.printed', { path: res.path }));
  } catch (err) { showError(err); }
}

async function cancelDocument(doc) {
  const reason = doc.kind === 'order'
    ? ((await confirmModal(t('doc.cancel_order_title'), t('doc.cancel_order_text', { n: doc.display }), t('doc.cancel'))) ? '' : null)
    : await promptModal(t(doc.kind === 'sale' ? 'doc.cancel_sale_title' : 'doc.cancel_title', { n: doc.display }), t('doc.cancel_reason'), '', true);
  if (reason === null) return;
  try {
    const res = await api('POST', '/api/documents/' + doc.id + '/cancel', { reason });
    toastOk(doc.kind === 'order' ? t('doc.order_cancelled') : t('doc.cancelled_ok', { n: res.number }));
    await afterDocumentSaved(doc.kind === 'order' ? doc.id : res.id);
  } catch (err) { showError(err); }
}

// ------------------------------------------------------------ line editor
//
// One editor for receipts, adjustments, returns to the supplier and orders:
// a header (supplier, date, numbers, reason), a scan/search field, the lines
// and the totals. A draft is kept in the browser until it is saved.

const EDITORS = {
  receipt: { title: 'edit.receipt', supplier: true, supplierDoc: true, cost: 'cost', newProduct: true, lots: true },
  adjustment: { title: 'edit.adjustment', reason: true, direction: true, cost: 'avg' },
  return_supplier: { title: 'edit.return_supplier', supplier: true, reasonText: true, cost: 'cost' },
};

function draftKey(kind) {
  return 'almacen.draft.' + kind;
}

function loadDraft(kind) {
  try { return JSON.parse(localStorage.getItem(draftKey(kind)) || 'null'); } catch { return null; }
}

function saveDraft(kind, draft) {
  try { localStorage.setItem(draftKey(kind), JSON.stringify(draft)); } catch { /* private mode */ }
}

function dropDraft(kind) {
  try { localStorage.removeItem(draftKey(kind)); } catch { /* private mode */ }
}

function productById(id) {
  return S.lists.products.items.find((p) => p.id === id);
}

// Open a new editor (or the same-day edit of `doc`). `prefill` starts it with
// lines (an order turned into a receipt, a count).
async function openEditor(kind, doc, prefill) {
  const pane = { kind: 'editor', view: 'documents', doc: kind, id: doc ? doc.id : null, number: doc ? doc.display : '' };
  if (doc) {
    pane.data = {
      supplier_id: doc.supplier_id, date: doc.date, supplier_doc: doc.supplier_doc, reason: doc.reason, notes: doc.notes,
      direction: doc.lines.some((l) => l.qty > 0) ? 'in' : 'out',
      lines: doc.lines.map((l) => ({
        product_id: l.product_id, qty: kind === 'return_supplier' || kind === 'adjustment' ? Math.abs(l.qty) : l.qty,
        unit_cost_cents: l.unit_cost_cents, lot: l.lot, expiry: l.expiry || '',
      })),
    };
  } else if (prefill) {
    pane.data = prefill;
  } else {
    pane.data = loadDraft(kind) || { supplier_id: null, date: S.boot.today, supplier_doc: '', reason: kind === 'adjustment' ? 'merma' : '', notes: '', direction: 'out', lines: [] };
    pane.restored = Boolean(loadDraft(kind) && loadDraft(kind).lines.length);
  }
  pane.snapshot = JSON.stringify(pane.data);
  showView('documents');
  return showPane(pane);
}

function addLine(pane, product, qty) {
  const lines = pane.data.lines;
  const cfg = EDITORS[pane.doc];
  // Scanning the same product again raises its quantity (not for lots).
  const same = lines.find((l) => l.product_id === product.id && !l.lot && !l.expiry);
  if (same) {
    same.qty = (Number(same.qty) || 0) + (qty || 1);
  } else {
    lines.push({
      product_id: product.id,
      qty: qty || 1,
      unit_cost_cents: cfg && cfg.cost === 'avg' ? product.avg_cost_cents : product.cost_cents,
      lot: '', expiry: '',
    });
  }
  pane.lastAdded = product.id;
  persist(pane);
  renderPane();
}

function persist(pane) {
  if (!pane.id) saveDraft(pane.doc, pane.data);
}

// The product search of an editor: barcode or internal code + Enter adds
// the product; typing a name shows suggestions.
function productPicker(onPick, placeholder) {
  const box = h('div', { class: 'picker' });
  const field = h('input', { type: 'search', class: 'scan', placeholder: placeholder || t('edit.scan_hint'), autocomplete: 'off', spellcheck: 'false' });
  const list = h('div', { class: 'picker-list', hidden: true });
  let found = [];
  let cursor = 0;
  const show = () => {
    const q = field.value.trim();
    const tokens = normalize(q).split(/\s+/).filter(Boolean);
    if (!tokens.length || /^\d{6,14}$/.test(q)) { list.hidden = true; found = []; return; }
    found = S.lists.products.items
      .filter((p) => tokens.every((tok) => p._name.includes(tok) || normalize(p.sku).includes(tok)))
      .sort((a, b) => (b.active - a.active) || nameCompare.compare(a.name, b.name))
      .slice(0, 8);
    cursor = 0;
    setChildren(list, found.length ? found.map((p, i) => h('div', {
      class: 'picker-row' + (i === cursor ? ' on' : '') + (p.active ? '' : ' dim'),
      onmousedown: (e) => { e.preventDefault(); pick(p); },
    }, h('span', null, productTitle(p)), h('span', { class: 'muted' }, stockText(p.stock) + ' · ' + money(p.price_cents)))) : h('div', { class: 'picker-row muted' }, t('list.none_match')));
    list.hidden = false;
  };
  const pick = (p) => {
    field.value = '';
    list.hidden = true;
    onPick(p);
  };
  field.addEventListener('input', show);
  field.addEventListener('blur', () => setTimeout(() => { list.hidden = true; }, 150));
  field.addEventListener('keydown', async (e) => {
    if (e.key === 'ArrowDown' && found.length) { e.preventDefault(); cursor = Math.min(found.length - 1, cursor + 1); show2(); }
    else if (e.key === 'ArrowUp' && found.length) { e.preventDefault(); cursor = Math.max(0, cursor - 1); show2(); }
    else if (e.key === 'Enter') {
      e.preventDefault();
      const q = field.value.trim();
      if (!q) return;
      const byCode = S.lists.products.items.find((p) => (p.ean && p.ean === q) || p.sku.toLowerCase() === q.toLowerCase());
      if (byCode) { pick(byCode); return; }
      if (found.length) { pick(found[cursor]); return; }
      if (/^\d{6,14}$/.test(q)) {
        field.value = '';
        onPick(null, q);
      }
    }
  });
  function show2() {
    Array.from(list.children).forEach((row, i) => row.classList.toggle('on', i === cursor));
  }
  box.append(field, list);
  box.field = field;
  return box;
}

// A new product typed in the middle of a receipt.
function quickProduct(ean) {
  return new Promise((resolve) => {
    const f = {
      name: h('input', { type: 'text', class: 'grow' }),
      variant: h('input', { type: 'text', class: 'grow', placeholder: t('product.variant_hint') }),
      ean: h('input', { type: 'text', class: 'grow', value: ean || '', inputmode: 'numeric' }),
      category: h('select', null, h('option', { value: '' }, t('product.no_category')), CAT.categories.map((c) => h('option', { value: String(c.id) }, c.name))),
      cost: h('input', { type: 'text', class: 'narrow-num money', inputmode: 'decimal' }),
      price: h('input', { type: 'text', class: 'narrow-num money', inputmode: 'decimal' }),
    };
    let done = false;
    openModal({
      title: t('edit.new_product'),
      body: h('div', { class: 'kv' },
        kvRow('f.name', f.name), kvRow('f.variant', f.variant), kvRow('f.ean', f.ean), kvRow('f.category_id', f.category),
        kvRow('f.cost_cents', f.cost), kvRow('f.price_cents', f.price)),
      buttons: [
        { label: t('app.cancel'), value: null },
        {
          label: t('edit.create_add'), primary: true, keepOpen: true, onclick: async (close) => {
            const cost = parseMoney(f.cost.value);
            const price = parseMoney(f.price.value);
            if (!f.name.value.trim()) { toast(t('error.name_empty'), true); f.name.focus(); return; }
            if (cost === null || price === null) { toast(t('error.amount_invalid'), true); return; }
            try {
              const res = await api('POST', '/api/products', {
                name: f.name.value, variant: f.variant.value, ean: f.ean.value, category_id: f.category.value ? Number(f.category.value) : null,
                cost_cents: cost, price_cents: price, min_stock: CAT.stock.default_min_stock || 0, active: true,
              });
              await reloadList('products');
              done = true;
              close(true);
              resolve(productById(res.id));
            } catch (err) { showError(err); }
          },
        },
      ],
      onClose: () => { if (!done) resolve(null); },
    });
    setTimeout(() => (ean ? f.name : f.name).focus(), 0);
  });
}

function editorBody(pane) {
  const kind = pane.doc;
  const cfg = EDITORS[kind] || {};
  const data = pane.data;
  const header = [];
  if (cfg.supplier) {
    const sel = h('select', { class: 'sup-select' }, h('option', { value: '' }, t('edit.choose_supplier')),
      CAT.suppliers.filter((s) => s.active || s.id === data.supplier_id).map((s) => h('option', { value: String(s.id) }, s.name)));
    sel.value = data.supplier_id ? String(data.supplier_id) : '';
    sel.addEventListener('change', () => { data.supplier_id = sel.value ? Number(sel.value) : null; persist(pane); });
    header.push(h('label', { class: 'mini' }, t('f.supplier_id'), sel));
  }
  const date = h('input', { type: 'date', value: data.date, max: S.boot.today });
  date.addEventListener('change', () => { data.date = date.value; persist(pane); });
  header.push(h('label', { class: 'mini' }, t('edit.date'), date));
  if (cfg.supplierDoc) {
    const their = h('input', { type: 'text', value: data.supplier_doc || '', placeholder: t('edit.their_doc_hint') });
    their.addEventListener('input', () => { data.supplier_doc = their.value; persist(pane); });
    header.push(h('label', { class: 'mini' }, t('edit.their_doc'), their));
  }
  if (cfg.reason) {
    const reason = h('select', null, REASONS.map((r) => h('option', { value: r }, t('reason.' + r))));
    reason.value = data.reason || 'merma';
    reason.addEventListener('change', () => { data.reason = reason.value; persist(pane); renderPane(); });
    header.push(h('label', { class: 'mini' }, t('edit.reason'), reason));
  }
  if (cfg.direction) {
    const dir = h('select', null, h('option', { value: 'out' }, t('edit.dir_out')), h('option', { value: 'in' }, t('edit.dir_in')));
    dir.value = data.direction || 'out';
    dir.addEventListener('change', () => { data.direction = dir.value; persist(pane); renderPane(); });
    header.push(h('label', { class: 'mini' }, t('edit.direction'), dir));
  }
  if (cfg.reasonText) {
    const reason = h('input', { type: 'text', value: data.reason || '', placeholder: t('edit.return_reason_hint') });
    reason.addEventListener('input', () => { data.reason = reason.value; persist(pane); });
    header.push(h('label', { class: 'mini grow' }, t('edit.reason'), reason));
  }

  const picker = productPicker(async (product, unknownCode) => {
    if (!product && unknownCode) {
      if (!cfg.newProduct) { toast(t('scan.unknown', { code: unknownCode }), true); return; }
      product = await quickProduct(unknownCode);
      if (!product) return;
    }
    addLine(pane, product, 1);
  });
  pane.picker = picker;

  const costLabel = cfg.cost === 'avg' ? t('lines.avg_cost') : t('lines.cost');
  // Lot columns: always on receipts, on adjustments only for "caducado".
  const withLots = Boolean(window.lotCells && (cfg.lots || (cfg.lotsWhen && cfg.lotsWhen(data))));
  const lines = data.lines.map((line, index) => {
    const p = productById(line.product_id) || { name: '#' + line.product_id, variant: '', stock: 0, sku: '' };
    const qty = h('input', { type: 'number', class: 'qty', min: '1', step: '1', value: String(line.qty) });
    qty.addEventListener('input', () => { line.qty = Math.max(0, Math.round(Number(qty.value) || 0)); persist(pane); updateTotals(); });
    qty.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); pane.picker.field.focus(); } });
    const cost = h('input', { type: 'text', class: 'money', inputmode: 'decimal', value: amountText(line.unit_cost_cents), readonly: cfg.cost === 'avg' });
    cost.addEventListener('input', () => { const c = parseMoney(cost.value); line.unit_cost_cents = c === null ? line.unit_cost_cents : c; cost.classList.toggle('invalid', c === null); persist(pane); updateTotals(); });
    const cells = [
      h('td', null, productTitle(p), h('div', { class: 'muted small' }, p.sku + ' · ' + stockText(p.stock))),
      h('td', { class: 'num' }, qty),
      h('td', { class: 'num' }, cost),
      h('td', { class: 'num line-amount' }, money((line.qty || 0) * line.unit_cost_cents)),
    ];
    if (withLots) cells.push(...window.lotCells(line, pane));
    cells.push(h('td', null, h('button', { class: 'icon-x', type: 'button', title: t('edit.remove_line'), onclick: () => { data.lines.splice(index, 1); persist(pane); renderPane(); } }, '×')));
    return h('tr', { class: line.product_id === pane.lastAdded ? 'just-added' : '' }, cells);
  });
  const heads = [t('lines.product'), t('lines.qty'), costLabel, t(kind === 'adjustment' ? 'lines.value' : 'lines.amount')];
  if (withLots) heads.push(...(cfg.lots ? [t('lines.lot'), t('lines.expiry')] : [t('lines.lot'), '']));
  heads.push('');
  const totals = h('div', { class: 'doc-total' });
  function updateTotals() {
    const units = data.lines.reduce((s, l) => s + (Number(l.qty) || 0), 0);
    const total = data.lines.reduce((s, l) => s + (Number(l.qty) || 0) * l.unit_cost_cents, 0);
    const sign = kind === 'adjustment' && data.direction !== 'in' ? -1 : 1;
    setChildren(totals, h('span', null, t('doc.units', { n: qtyText(units) })), h('b', null, t('doc.total') + ' ' + money(sign * total)));
    const amounts = document.querySelectorAll('.editor .line-amount');
    data.lines.forEach((l, i) => { if (amounts[i]) amounts[i].textContent = money((l.qty || 0) * l.unit_cost_cents); });
  }
  updateTotals();
  const notes = h('textarea', { class: 'notes small-notes', placeholder: t('f.notes'), spellcheck: 'false' });
  notes.value = data.notes || '';
  notes.addEventListener('input', () => { data.notes = notes.value; persist(pane); });

  return h('div', { class: 'card editor' },
    h('div', { class: 'card-head' },
      h('span', { class: 'avatar doc big ' + kind }, KIND_SHORT[kind]),
      h('div', { class: 'card-title' },
        h('h1', null, pane.id ? t('edit.editing', { n: pane.number || '' }) : t(cfg.title)),
        h('div', { class: 'meta' }, pane.restored ? h('span', { class: 'badge warn' }, t('edit.draft_restored')) : null, h('span', { class: 'muted' }, t('edit.saved_hint')))),
      h('div', { class: 'card-actions' },
        h('button', { class: 'btn', type: 'button', onclick: () => discardEditor(pane) }, t(pane.id ? 'app.cancel' : 'edit.discard')),
        h('button', { class: 'btn primary', type: 'button', onclick: () => saveEditor(pane) }, t('edit.save_' + kind)))),
    h('div', { class: 'panel editor-head' }, header),
    h('div', { class: 'panel editor-lines' },
      h('div', { class: 'picker-row-wrap' }, picker, cfg.newProduct ? h('button', { class: 'btn', type: 'button', onclick: async () => { const p = await quickProduct(''); if (p) addLine(pane, p, 1); } }, t('edit.new_product')) : null),
      data.lines.length
        ? h('div', { class: 'scroll editor-scroll' }, h('table', { class: 'tbl' },
          h('thead', null, h('tr', null, heads.map((x, i) => h('th', {
            // The lot column of a receipt is hidden in simple mode (see lotCells).
            class: (i >= 1 && i <= 3 ? 'num' : '') + (withLots && cfg.lots && i === 4 ? ' full-only' : ''),
          }, x)))),
          h('tbody', null, lines)))
        : h('p', { class: 'muted pad' }, t('edit.no_lines')),
      totals,
      notes));
}

async function discardEditor(pane) {
  if (!pane.id && pane.data.lines.length) {
    const yes = await confirmModal(t('edit.discard_title'), t('edit.discard_text'), t('edit.discard'));
    if (!yes) return;
  }
  if (!pane.id) dropDraft(pane.doc);
  pane.snapshot = JSON.stringify(pane.data);
  if (pane.id) { S.pane = null; showDocument(pane.id); return; }
  S.pane = null;
  renderPane();
}

function editorInput(pane) {
  const kind = pane.doc;
  const data = pane.data;
  const sign = kind === 'adjustment' && data.direction !== 'in' ? -1 : 1;
  return {
    kind,
    date: data.date,
    supplier_id: data.supplier_id,
    supplier_doc: data.supplier_doc || '',
    reason: data.reason || '',
    notes: data.notes || '',
    order_id: data.order_id || null,
    lines: data.lines.filter((l) => l.qty > 0).map((l) => ({
      product_id: l.product_id,
      qty: sign * l.qty,
      unit_cost_cents: EDITORS[kind] && EDITORS[kind].cost === 'avg' ? null : l.unit_cost_cents,
      lot: l.lot || '',
      expiry: l.expiry || null,
      lot_id: l.lot_id || null,
    })),
  };
}

async function saveEditor(pane) {
  const body = editorInput(pane);
  if (!body.lines.length) { toast(t('error.no_lines'), true); return false; }
  try {
    const res = pane.id ? await api('PUT', '/api/documents/' + pane.id, body) : await api('POST', '/api/documents', body);
    if (!pane.id) dropDraft(pane.doc);
    pane.snapshot = JSON.stringify(pane.data);
    toastOk(t('edit.saved_' + pane.doc, { n: res.number, units: qtyText(res.units) }));
    await afterDocumentSaved(res.id);
    return true;
  } catch (err) {
    showError(err);
    return false;
  }
}

registerPane('editor', {
  render(pane, el) {
    setChildren(el, editorBody(pane));
    if (pane.picker) pane.picker.field.focus();
  },
  dirty: (pane) => JSON.stringify(pane.data) !== pane.snapshot && pane.data.lines.length > 0,
  async leave(pane) {
    if (!this.dirty(pane)) return true;
    // A new document keeps its draft: nothing is lost by leaving.
    if (!pane.id) return true;
    const choice = await askUnsaved();
    if (choice === 'discard') return true;
    if (choice === 'save') return saveEditor(pane);
    return false;
  },
  save: (pane) => saveEditor(pane),
});

// Top bar: "Recibir" (F3).
STARTUP.push(async () => {
  const btn = $('receiveBtn');
  btn.textContent = t('top.receive');
  btn.title = t('top.receive') + ' (F3)';
  btn.hidden = false;
  btn.addEventListener('click', () => openEditor('receipt'));
  KEYS.F3 = () => openEditor('receipt');
});
