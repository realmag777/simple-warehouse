'use strict';

/* Stage 7: price labels, the member lookup on a sale (the members program
 * on this computer, read-only) and draft orders prepared by Claude. */

// ------------------------------------------------------------ price labels

// Ask how many labels of each product and where on the sheet to start,
// then save the A4 label sheet as PDF.
window.printLabels = function printLabels(ids, copies) {
  const items = ids.map((id, i) => ({ product: productById(id), copies: copies ? copies[i] : 1 })).filter((x) => x.product);
  if (!items.length) { toast(t('list.none_match'), true); return; }
  const fields = items.map((x) => {
    const field = h('input', { type: 'number', class: 'qty', min: '0', max: '500', value: String(Math.max(0, x.copies)) });
    return { x, field };
  });
  const start = h('select', null, Array.from({ length: 24 }, (_, i) => h('option', { value: String(i) }, String(i + 1))));
  const total = h('span', { class: 'muted' });
  const count = () => fields.reduce((s, f) => s + Math.max(0, Math.round(Number(f.field.value) || 0)), 0);
  const update = () => { total.textContent = t('labels.total', { n: count() }); };
  fields.forEach((f) => f.field.addEventListener('input', update));
  update();
  openModal({
    title: t('labels.title'),
    wide: true,
    body: h('div', null,
      h('div', { class: 'scroll labels-scroll' }, h('table', { class: 'tbl' },
        h('thead', null, h('tr', null, h('th', null, t('lines.product')), h('th', null, t('f.ean')), h('th', { class: 'num' }, t('lines.price')), h('th', { class: 'num' }, t('labels.copies')))),
        h('tbody', null, fields.map(({ x, field }) => h('tr', null,
          h('td', null, productTitle(x.product)), h('td', { class: 'muted' }, x.product.ean || x.product.sku),
          h('td', { class: 'num' }, money(x.product.price_cents)), h('td', { class: 'num' }, field)))))),
      h('div', { class: 'kv', style: 'margin-top:12px' },
        kvRow('labels.start', start, 'labels.start_help'),
        h('span'), total)),
    buttons: [
      { label: t('app.cancel'), value: null },
      {
        label: t('labels.make'), primary: true, keepOpen: true, onclick: async (close) => {
          const body = { start: Number(start.value), items: fields.map(({ x, field }) => ({ id: x.product.id, copies: Math.max(0, Math.round(Number(field.value) || 0)) })).filter((i) => i.copies > 0) };
          if (!body.items.length) { toast(t('labels.none'), true); return; }
          try {
            await download('/api/print/labels.pdf', 'etiquetas-' + S.boot.today + '.pdf', body);
            close(true);
          } catch (err) { showError(err); }
        },
      },
    ],
  });
};

// Labels of what a receipt brought in: one per unit received.
DOC_ACTIONS.push({
  key: 'labels.of_receipt',
  show: (doc) => doc.kind === 'receipt' && !doc.cancels && doc.lines.some((l) => l.qty > 0),
  run: (doc) => {
    const lines = doc.lines.filter((l) => l.qty > 0);
    window.printLabels(lines.map((l) => l.product_id), lines.map((l) => l.qty));
  },
});

// ------------------------------------------------ member lookup on a sale

// A small search next to "Cliente": by member number or name, through the
// members program on this computer. Nothing breaks when it is closed.
window.memberLookupButton = function memberLookupButton(pane) {
  return h('button', { class: 'btn small', type: 'button', title: t('member.lookup_help'), onclick: () => memberLookup(pane) }, t('member.lookup'));
};

async function memberLookup(pane) {
  const field = h('input', { type: 'search', class: 'grow', placeholder: t('member.search_hint') });
  const list = h('div', { class: 'member-list' }, h('p', { class: 'muted' }, t('member.type')));
  let timer = null;
  let close = null;
  const search = async () => {
    const q = field.value.trim();
    if (!q) { setChildren(list, h('p', { class: 'muted' }, t('member.type'))); return; }
    try {
      const res = await api('GET', '/api/members/search?q=' + encodeURIComponent(q));
      if (!res.available) { setChildren(list, h('p', { class: 'short-stock' }, t('member.not_running'))); return; }
      setChildren(list, res.members.length
        ? res.members.map((m) => h('button', {
          class: 'choice', type: 'button',
          onclick: () => {
            pane.sale.customer = m.name;
            pane.sale.customer_ref = String(m.number);
            keepSale(pane.sale);
            close(null);
            renderPane();
          },
        }, h('span', { class: 'avatar' }, initialsOf(m.name)), h('span', null, h('b', null, m.name), h('br'), h('span', { class: 'muted' }, t('member.number', { n: m.number }) + (m.active ? '' : ' · ' + t('member.inactive'))))))
        : h('p', { class: 'muted' }, t('list.none_match')));
    } catch (err) { setChildren(list, h('p', { class: 'short-stock' }, err.message)); }
  };
  field.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(search, 250); });
  field.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); const first = list.querySelector('.choice'); if (first) first.click(); } });
  close = openModal({
    title: t('member.title'),
    body: h('div', { class: 'member-lookup' }, field, list),
    buttons: [
      pane.sale.customer_ref ? { label: t('member.clear'), onclick: () => { pane.sale.customer = ''; pane.sale.customer_ref = ''; keepSale(pane.sale); renderPane(); } } : null,
      { label: t('app.close'), value: null },
    ].filter(Boolean),
  });
  field.focus();
}

// ------------------------------------------------------------ draft orders

DOC_ACTIONS.push({
  key: 'order.confirm_draft',
  primary: true,
  show: (doc) => doc.kind === 'order' && doc.status === 'draft',
  run: async (doc) => {
    try {
      await api('POST', '/api/documents/' + doc.id + '/confirm');
      toastOk(t('order.confirmed', { n: doc.display }));
      await afterDocumentSaved(doc.id);
    } catch (err) { showError(err); }
  },
});
