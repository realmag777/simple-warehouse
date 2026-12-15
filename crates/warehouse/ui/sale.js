'use strict';

/* The counter: a quick sale. Scan or search, quantities, price (the PVP is
 * prefilled and can be changed; the change is logged), discounts, payment
 * method, "Cobrar". The sale is saved at once on "Cobrar" (click or F9);
 * the scanner's Enter only adds lines. The sale being made is kept in the
 * browser until it is charged, so a reload loses nothing. */

const SALE_KEY = 'almacen.sale';

function blankSale() {
  return { lines: [], discount: '', customer: '', customer_ref: '', payment: null, given: '' };
}

function loadSale() {
  try { return JSON.parse(localStorage.getItem(SALE_KEY) || 'null') || blankSale(); } catch { return blankSale(); }
}

function keepSale(sale) {
  try { localStorage.setItem(SALE_KEY, JSON.stringify(sale)); } catch { /* private mode */ }
}

function openSale() {
  if (S.pane && S.pane.kind === 'sale') {
    if (S.pane.picker) S.pane.picker.field.focus();
    return Promise.resolve(true);
  }
  return showPane({ kind: 'sale', view: S.view, id: null, sale: loadSale() });
}

function saleAdd(pane, product) {
  const sale = pane.sale;
  const same = sale.lines.find((l) => l.product_id === product.id && l.price === null && !l.discount);
  if (same) same.qty += 1;
  else sale.lines.push({ product_id: product.id, qty: 1, price: null, discount: '' });
  pane.lastAdded = product.id;
  keepSale(sale);
  renderPane();
}

// Cents of a line: units × price − discount; `price` null means the PVP.
function saleLine(line) {
  const p = productById(line.product_id) || { price_cents: 0 };
  const price = line.price === null ? p.price_cents : line.price;
  const discount = parseMoney(line.discount || '') || 0;
  return { product: p, price, discount, amount: line.qty * price - discount };
}

function saleTotals(sale) {
  const subtotal = sale.lines.reduce((s, l) => s + saleLine(l).amount, 0);
  const discount = parseMoney(sale.discount || '') || 0;
  return { subtotal, discount, total: subtotal - discount, units: sale.lines.reduce((s, l) => s + l.qty, 0) };
}

// Units wanted per product beyond the computed stock.
function saleShort(sale) {
  const wanted = {};
  for (const l of sale.lines) wanted[l.product_id] = (wanted[l.product_id] || 0) + l.qty;
  return Object.keys(wanted).map(Number).filter((id) => {
    const p = productById(id);
    return p && wanted[id] > p.stock;
  });
}

function saleBody(pane) {
  const sale = pane.sale;
  const methods = (S.overview && S.overview.payments) || ['cash', 'card', 'bizum'];
  if (!sale.payment || !methods.includes(sale.payment)) sale.payment = methods[0];
  const short = saleShort(sale);

  const picker = productPicker((product, unknownCode) => {
    if (!product) { toast(t('scan.unknown', { code: unknownCode }), true); return; }
    saleAdd(pane, product);
  }, t('sale.scan_hint'));
  picker.classList.add('big');
  pane.picker = picker;

  const rows = sale.lines.map((line, index) => {
    const { product: p, price, amount } = saleLine(line);
    const minus = h('button', { class: 'step', type: 'button', onclick: () => { if (line.qty > 1) { line.qty -= 1; keepSale(sale); renderPane(); } } }, '−');
    const plus = h('button', { class: 'step', type: 'button', onclick: () => { line.qty += 1; keepSale(sale); renderPane(); } }, '+');
    const qty = h('input', { type: 'number', class: 'qty', min: '1', value: String(line.qty) });
    qty.addEventListener('change', () => { line.qty = Math.max(1, Math.round(Number(qty.value) || 1)); keepSale(sale); renderPane(); });
    const priceBox = h('input', { type: 'text', class: 'money' + (line.price !== null && line.price !== p.price_cents ? ' changed' : ''), inputmode: 'decimal', value: amountText(price), title: t('sale.price_hint') });
    priceBox.addEventListener('change', () => {
      const c = parseMoney(priceBox.value);
      if (c === null || c < 0) { toast(t('error.amount_invalid'), true); priceBox.value = amountText(price); return; }
      line.price = c === p.price_cents ? null : c;
      keepSale(sale);
      renderPane();
    });
    const disc = h('input', { type: 'text', class: 'money', inputmode: 'decimal', value: line.discount || '', placeholder: '0,00' });
    disc.addEventListener('change', () => {
      const c = parseMoney(disc.value);
      if (c === null || c < 0) { toast(t('error.amount_invalid'), true); disc.value = line.discount || ''; return; }
      line.discount = c ? amountText(c) : '';
      keepSale(sale);
      renderPane();
    });
    const isShort = short.includes(line.product_id);
    return h('tr', { class: (line.product_id === pane.lastAdded ? 'just-added' : '') },
      h('td', null, productTitle(p),
        h('div', { class: 'muted small' }, p.sku + ' · ', h('span', { class: isShort ? 'short-stock' : '' }, isShort ? t('sale.short', { n: qtyText(p.stock) }) : stockText(p.stock)))),
      h('td', { class: 'num nowrap' }, minus, qty, plus),
      h('td', { class: 'num' }, priceBox, line.price !== null && line.price !== p.price_cents ? h('div', { class: 'muted small' }, t('sale.pvp') + ' ' + money(p.price_cents)) : null),
      h('td', { class: 'num full-only' }, disc),
      h('td', { class: 'num amount' }, money(amount)),
      h('td', null, h('button', { class: 'icon-x', type: 'button', title: t('edit.remove_line'), onclick: () => { sale.lines.splice(index, 1); keepSale(sale); renderPane(); } }, '×')));
  });

  const totals = saleTotals(sale);
  const customer = h('input', { type: 'text', value: sale.customer, placeholder: t('sale.customer_hint') });
  customer.addEventListener('input', () => { sale.customer = customer.value; keepSale(sale); });
  const discount = h('input', { type: 'text', class: 'money', inputmode: 'decimal', value: sale.discount, placeholder: '0,00' });
  discount.addEventListener('change', () => {
    const c = parseMoney(discount.value);
    if (c === null || c < 0) { toast(t('error.amount_invalid'), true); discount.value = sale.discount; return; }
    sale.discount = c ? amountText(c) : '';
    keepSale(sale);
    renderPane();
  });
  const given = h('input', { type: 'text', class: 'money', inputmode: 'decimal', value: sale.given, placeholder: '0,00' });
  const change = h('span', { class: 'change' });
  const showChange = () => {
    const g = parseMoney(given.value);
    change.textContent = g && g >= totals.total ? t('sale.change', { m: money(g - totals.total) }) : '';
  };
  given.addEventListener('input', () => { sale.given = given.value; keepSale(sale); showChange(); });
  showChange();

  const payButtons = methods.map((m) => h('button', {
    class: 'pay-btn' + (sale.payment === m ? ' on' : ''), type: 'button',
    onclick: () => { sale.payment = m; keepSale(sale); renderPane(); },
  }, t('pay.' + m)));

  const blocked = Boolean(short.length && S.overview && S.overview.sell_without_stock === false);
  const last = pane.last;
  return h('div', { class: 'card sale' },
    h('div', { class: 'card-head' },
      h('span', { class: 'avatar doc big sale' }, 'V'),
      h('div', { class: 'card-title' }, h('h1', null, t('sale.title')), h('div', { class: 'meta' }, h('span', { class: 'muted' }, t('sale.keys')))),
      h('div', { class: 'card-actions' },
        sale.lines.length ? h('button', { class: 'btn', type: 'button', onclick: () => clearSale(pane) }, t('sale.clear')) : null)),
    last ? h('div', { class: 'panel last-sale' },
      h('span', { class: 'ok-mark' }, '✓'),
      h('span', null, t('sale.done', { n: last.number, m: money(last.total_cents), p: t('pay.' + last.payment) })),
      h('span', { class: 'grow' }),
      h('button', { class: 'btn small', type: 'button', onclick: () => printDocument(last.id) }, t('sale.print_note')),
      h('button', { class: 'btn small', type: 'button', onclick: () => showDocument(last.id) }, t('sale.see'))) : null,
    h('div', { class: 'panel sale-scan' }, picker),
    h('div', { class: 'panel sale-lines' },
      sale.lines.length
        ? h('div', { class: 'scroll sale-scroll' }, h('table', { class: 'tbl' },
          h('thead', null, h('tr', null, h('th', null, t('lines.product')), h('th', { class: 'num' }, t('lines.qty')), h('th', { class: 'num' }, t('lines.price')),
            h('th', { class: 'num full-only' }, t('lines.discount')), h('th', { class: 'num' }, t('lines.amount')), h('th'))),
          h('tbody', null, rows)))
        : h('p', { class: 'muted pad big-hint' }, t('sale.empty'))),
    h('div', { class: 'panel sale-foot' },
      h('div', { class: 'sale-extra' },
        h('label', { class: 'mini full-only' }, t('sale.customer'), customer, window.memberLookupButton ? window.memberLookupButton(pane) : null),
        h('label', { class: 'mini full-only' }, t('sale.discount_total'), discount),
        sale.payment === 'cash' ? h('label', { class: 'mini' }, t('sale.given'), given, change) : null),
      h('div', { class: 'sale-pay' },
        h('div', { class: 'sale-total' }, h('span', { class: 'k' }, t('sale.total', { n: qtyText(totals.units) })), h('span', { class: 'v' }, money(totals.total))),
        h('div', { class: 'pay-row' }, payButtons),
        short.length ? h('div', { class: 'short-warn' }, blocked ? t('sale.short_blocked') : t('sale.short_warn')) : null,
        h('button', { class: 'btn primary charge', type: 'button', disabled: !sale.lines.length || blocked, onclick: () => charge(pane) }, t('sale.charge')))));
}

async function clearSale(pane) {
  const yes = await confirmModal(t('sale.clear'), t('sale.clear_text'), t('sale.clear'));
  if (!yes) return;
  pane.sale = blankSale();
  keepSale(pane.sale);
  renderPane();
}

async function charge(pane) {
  const sale = pane.sale;
  if (!sale.lines.length || pane.charging) return;
  const totals = saleTotals(sale);
  const body = {
    kind: 'sale',
    date: S.boot.today,
    payment: sale.payment,
    customer: sale.customer || '',
    customer_ref: sale.customer_ref || '',
    discount_cents: totals.discount,
    lines: sale.lines.map((l) => {
      const x = saleLine(l);
      return { product_id: l.product_id, qty: l.qty, unit_price_cents: x.price, discount_cents: x.discount };
    }),
  };
  pane.charging = true;
  try {
    const res = await api('POST', '/api/documents', body);
    pane.last = { id: res.id, number: res.number, total_cents: res.total_cents, payment: sale.payment };
    pane.sale = blankSale();
    keepSale(pane.sale);
    toastOk(t('sale.saved', { n: res.number, m: money(res.total_cents) }));
    if (res.short && res.short.length) {
      const names = res.short.map((s) => productTitle(productById(s.product_id) || { name: '#' + s.product_id })).join(', ');
      setTimeout(() => toast(t('sale.sold_short', { names }), true), 1600);
    }
    await Promise.all([reloadList('products'), reloadList('documents')]);
    await loadOverview();
    renderPane();
  } catch (err) {
    showError(err);
  } finally {
    pane.charging = false;
  }
}

registerPane('sale', {
  render(pane, el) {
    setChildren(el, saleBody(pane));
    if (pane.picker) pane.picker.field.focus();
  },
  // The sale in progress is kept in the browser: leaving loses nothing.
  leave: async () => true,
});

// ------------------------------------------------- returns (devolución)

window.saleReturn = async function saleReturn(doc) {
  let data;
  try { data = await api('GET', '/api/sales/' + doc.id + '/returnable'); } catch (err) { showError(err); return; }
  const inputs = [];
  const rows = data.lines.map((l) => {
    const left = l.sold - l.returned;
    const field = h('input', { type: 'number', class: 'qty', min: '0', max: String(left), value: String(left), disabled: left === 0 });
    inputs.push({ line: l, field });
    return h('tr', null,
      h('td', null, l.variant ? l.name + ' · ' + l.variant : l.name),
      h('td', { class: 'num' }, qtyText(l.sold)),
      h('td', { class: 'num' }, l.returned ? qtyText(l.returned) : ''),
      h('td', { class: 'num' }, field));
  });
  const reason = h('input', { type: 'text', class: 'grow', placeholder: t('sale.return_reason_hint') });
  openModal({
    title: t('doc.cancel_sale_title', { n: doc.display }),
    wide: true,
    body: h('div', null,
      h('table', { class: 'tbl' },
        h('thead', null, h('tr', null, h('th', null, t('lines.product')), h('th', { class: 'num' }, t('sale.sold')), h('th', { class: 'num' }, t('sale.returned')), h('th', { class: 'num' }, t('sale.to_return')))),
        h('tbody', null, rows)),
      h('div', { class: 'kv', style: 'margin-top:12px' }, h('span', { class: 'k' }, t('doc.cancel_reason')), reason),
      h('p', { class: 'set-help' }, t('sale.return_help'))),
    buttons: [
      { label: t('app.cancel'), value: null },
      {
        label: t('sale.do_return'), primary: true, keepOpen: true, onclick: async (close) => {
          if (!reason.value.trim()) { toast(t('error.reason_required'), true); reason.focus(); return; }
          const lines = inputs.map(({ line, field }) => ({ line_id: line.line_id, qty: Math.max(0, Math.round(Number(field.value) || 0)) })).filter((l) => l.qty > 0);
          if (!lines.length) { toast(t('error.no_lines'), true); return; }
          try {
            const res = await api('POST', '/api/sales/' + doc.id + '/return', { reason: reason.value, lines });
            close(true);
            toastOk(t('sale.returned_ok', { n: res.number, m: money(Math.abs(res.total_cents)) }));
            await afterDocumentSaved(res.id);
          } catch (err) { showError(err); }
        },
      },
    ],
  });
  setTimeout(() => reason.focus(), 0);
};

// Partial returns of a sale and the sale a return comes from, as links.
DOC_ACTIONS.push({
  key: 'sale.print_note',
  show: (doc) => doc.kind === 'sale' || doc.kind === 'return_sale',
  run: (doc) => printDocument(doc.id),
});

NEW_DOCS.unshift({ kind: 'sale', key: 'newdoc.sale', open: () => openSale() });

// Top bar: "Vender" (F2); "Cobrar" is F9 on the sale screen.
STARTUP.push(async () => {
  const btn = $('sellBtn');
  btn.textContent = t('top.sell');
  btn.title = t('top.sell') + ' (F2)';
  btn.hidden = false;
  btn.addEventListener('click', () => openSale());
  KEYS.F2 = () => openSale();
  KEYS.F9 = () => { if (S.pane && S.pane.kind === 'sale') charge(S.pane); };
});
