'use strict';

/* Estadísticas: the same place and button as in the members program.
 * Sales and margin per month, stock value at each month's end, best sellers
 * by units and by margin, sales per category and per payment method,
 * purchases per supplier, the cash of the day. Every report downloads as
 * CSV and PDF. */

function svgEl(tag, attrs, text) {
  const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const key of Object.keys(attrs || {})) el.setAttribute(key, attrs[key]);
  if (text !== undefined) el.textContent = text;
  return el;
}

function monthLabel(key) {
  const [y, m] = key.split('-').map(Number);
  const names = t('months.short').split(',');
  return names[m - 1] + (m === 1 ? ' ' + String(y).slice(2) : '');
}

// Bars of one or two series per month (the second drawn inside the first).
function monthChart(months, main, inner, label) {
  const W = 640, H = 160, top = 20, bottom = 22, side = 8;
  const max = Math.max(1, ...months.map((m) => Math.max(m[main], inner ? m[inner] : 0)));
  const slot = (W - side * 2) / months.length;
  const barW = Math.min(36, slot * 0.68);
  const svg = svgEl('svg', { class: 'chart', viewBox: '0 0 ' + W + ' ' + H, role: 'img', 'aria-label': label });
  svg.append(svgEl('line', { x1: side, x2: W - side, y1: H - bottom, y2: H - bottom, stroke: '#e5e5ea' }));
  months.forEach((m, i) => {
    const x = side + slot * i + (slot - barW) / 2;
    const last = i === months.length - 1;
    const barH = Math.round((H - top - bottom) * Math.max(0, m[main]) / max);
    const y = H - bottom - barH;
    svg.append(svgEl('rect', { x, y, width: barW, height: Math.max(barH, 1), rx: 4, fill: last ? '#007aff' : '#a9d1ff' }));
    if (inner) {
      const innerH = Math.round((H - top - bottom) * Math.max(0, m[inner]) / max);
      svg.append(svgEl('rect', { x: x + barW * 0.22, y: H - bottom - innerH, width: barW * 0.56, height: Math.max(innerH, 1), rx: 3, fill: '#34c759' }));
    }
    if (m[main] > 0) svg.append(svgEl('text', { x: x + barW / 2, y: y - 4, 'text-anchor': 'middle', class: 'val' }, moneyShort(m[main])));
    svg.append(svgEl('text', { x: x + barW / 2, y: H - 7, 'text-anchor': 'middle' }, monthLabel(m.month)));
  });
  return svg;
}

function reportLinks(name, extra) {
  const q = statsQuery() + (extra || '');
  const file = (ext) => () => download('/api/reports/' + name + '.' + ext + q, name + '-' + S.boot.today + '.' + ext).catch(showError);
  return h('span', { class: 'report-links' },
    h('button', { class: 'link-btn', type: 'button', onclick: file('csv') }, 'CSV'),
    h('button', { class: 'link-btn', type: 'button', onclick: file('pdf') }, 'PDF'));
}

function panelHead(title, links) {
  return h('div', { class: 'panel-head' }, h('h2', null, title), links || null);
}

const STATS = { period: 'month', from: null, to: null, best: 'units' };

function statsRange() {
  const today = S.boot.today;
  if (STATS.period === '12m') return [shiftDay(today, -365), today];
  if (STATS.period === 'custom' && STATS.from && STATS.to) return [STATS.from, STATS.to];
  return periodRange(STATS.period);
}

function statsQuery() {
  const [from, to] = statsRange();
  return '?from=' + from + '&to=' + to;
}

function groupTable(rows, cols) {
  return rows.length
    ? h('table', { class: 'tbl' },
      h('thead', null, h('tr', null, cols.map((c) => h('th', { class: c.num ? 'num' : '' }, c.title)))),
      h('tbody', null, rows.map((r) => h('tr', null, cols.map((c) => h('td', { class: c.num ? 'num' : '' }, c.cell(r)))))))
    : h('p', { class: 'muted pad' }, t('stats.nothing'));
}

function shareBar(value, max) {
  const width = max > 0 ? Math.max(2, Math.round((value / max) * 100)) : 0;
  return h('span', { class: 'share' }, h('i', { style: 'width:' + width + '%' }));
}

async function renderStats() {
  const pane = $('statsPane');
  let stats;
  try { stats = await api('GET', '/api/stats' + statsQuery()); } catch (err) { showError(err); return; }
  const [from, to] = statsRange();
  const period = h('select', null, ['today', 'month', 'prev', 'year', '12m', 'custom'].map((p) => h('option', { value: p }, t('stats.period_' + p))));
  period.value = STATS.period;
  period.addEventListener('change', async () => {
    if (period.value === 'custom') {
      const ok = await chooseRange();
      if (!ok) { period.value = STATS.period; return; }
      STATS.from = S.docFrom;
      STATS.to = S.docTo;
    }
    STATS.period = period.value;
    renderStats();
  });
  const best = STATS.best === 'margin' ? stats.by_margin : stats.by_units;
  const bestTabs = h('span', { class: 'mini-seg' },
    ['units', 'margin'].map((k) => h('button', { type: 'button', class: STATS.best === k ? 'active' : '', onclick: () => { STATS.best = k; renderStats(); } }, t('stats.best_by_' + k))));
  const maxCat = Math.max(0, ...stats.categories.map((c) => c.sales_cents));
  const [revenue, margin] = stats.totals;
  setChildren(pane, h('div', { class: 'stats' },
    h('div', { class: 'stats-left' },
      h('div', { class: 'panel' },
        panelHead(t('stats.monthly'), reportLinks('monthly')),
        h('div', { class: 'legend' }, h('span', null, h('i', { style: 'background:#a9d1ff' }), t('stats.sales')), h('span', null, h('i', { style: 'background:#34c759' }), t('stats.margin'))),
        monthChart(stats.months, 'sales_cents', 'margin_cents', t('stats.monthly'))),
      h('div', { class: 'panel' },
        panelHead(t('stats.stock_value_title')),
        monthChart(stats.months, 'stock_value_cents', null, t('stats.stock_value_title'))),
      h('div', { class: 'panel' },
        panelHead(t('stats.best'), h('span', { class: 'panel-tools' }, bestTabs, reportLinks(STATS.best))),
        groupTable(best, [
          { title: t('lines.product'), cell: (r) => h('a', { href: '#', onclick: (e) => { e.preventDefault(); showView('products'); showPane({ kind: 'product', view: 'products', id: r.product_id }); } }, r.variant ? r.name + ' · ' + r.variant : r.name) },
          { title: t('stats.units'), num: true, cell: (r) => qtyText(r.units) },
          { title: t('stats.sales'), num: true, cell: (r) => money(r.sales_cents) },
          { title: t('stats.margin'), num: true, cell: (r) => money(r.margin_cents) },
        ]))),
    h('div', { class: 'stats-left' },
      h('div', { class: 'panel' },
        h('div', { class: 'panel-head' }, h('h2', null, t('stats.period')), period),
        h('div', { class: 'month-box' },
          h('div', null, h('div', { class: 'k' }, t('stats.sales')), h('div', { class: 'v' }, money(revenue))),
          h('div', null, h('div', { class: 'k' }, t('stats.margin') + (revenue ? ' · ' + pct((margin / revenue) * 100) : '')), h('div', { class: 'v' }, money(margin)))),
        h('div', { class: 'muted small' }, formatDate(from) + ' – ' + formatDate(to))),
      cashPanel(),
      h('div', { class: 'panel' },
        panelHead(t('stats.by_category'), reportLinks('category')),
        groupTable(stats.categories, [
          { title: t('f.category_id'), cell: (r) => r.key || t('product.no_category_short') },
          { title: '', cell: (r) => shareBar(r.sales_cents, maxCat) },
          { title: t('stats.sales'), num: true, cell: (r) => money(r.sales_cents) },
          { title: t('stats.margin'), num: true, cell: (r) => money(r.margin_cents) },
        ])),
      h('div', { class: 'panel' },
        panelHead(t('stats.by_payment'), reportLinks('payment')),
        groupTable(stats.payments, [
          { title: t('pdf.payment'), cell: (r) => t('pay.' + r.key) },
          { title: t('stats.notes'), num: true, cell: (r) => qtyText(r.count) },
          { title: t('stats.sales'), num: true, cell: (r) => money(r.sales_cents) },
        ])),
      h('div', { class: 'panel' },
        panelHead(t('stats.by_supplier'), reportLinks('suppliers')),
        groupTable(stats.suppliers, [
          { title: t('pdf.supplier'), cell: (r) => r.key || '—' },
          { title: t('stats.receipts'), num: true, cell: (r) => qtyText(r.count) },
          { title: t('stats.spent'), num: true, cell: (r) => money(r.sales_cents) },
        ])))));
}

// Caja del día: sales of a day by payment method and the cash expected in
// the till; printed as the daily close.
function cashPanel() {
  const box = h('div', { class: 'panel cash-panel' });
  const date = h('input', { type: 'date', value: STATS.cashDate || S.boot.today, max: S.boot.today });
  const body = h('div');
  const load = async () => {
    STATS.cashDate = date.value;
    try {
      const day = await api('GET', '/api/cash?to=' + date.value);
      setChildren(body,
        groupTable(day.methods, [
          { title: t('pdf.payment'), cell: (r) => t('pay.' + r.payment) },
          { title: t('stats.notes'), num: true, cell: (r) => qtyText(r.sales) },
          { title: t('stats.returns'), num: true, cell: (r) => (r.returns_cents ? '−' + money(r.returns_cents) : '') },
          { title: t('stats.net'), num: true, cell: (r) => money(r.net_cents) },
        ]),
        h('div', { class: 'cash-total' },
          h('span', null, t('stats.total') + ' ', h('b', null, money(day.total_cents))),
          h('span', { class: 'cash-expected' }, t('stats.cash_expected') + ' ', h('b', null, money(day.cash_cents)))));
    } catch (err) { showError(err); }
  };
  date.addEventListener('change', load);
  setChildren(box,
    h('div', { class: 'panel-head' }, h('h2', null, t('stats.cash_day')), date,
      h('button', { class: 'btn small', type: 'button', onclick: () => download('/api/reports/cash.pdf?to=' + date.value, 'caja-' + date.value + '.pdf').catch(showError) }, t('stats.close_pdf'))),
    body);
  load();
  return box;
}

window.toggleStats = function toggleStats(open, silent) {
  S.statsOpen = open === undefined ? !S.statsOpen : open;
  $('statsPane').hidden = !S.statsOpen;
  $('cardPane').hidden = S.statsOpen;
  const btn = $('statsToggle');
  btn.textContent = S.statsOpen ? t('top.stats_hide') : t('top.stats');
  btn.classList.toggle('active', S.statsOpen);
  if (S.statsOpen && !silent) renderStats();
};

STARTUP.push(async () => {
  const btn = $('statsToggle');
  btn.hidden = false;
  btn.textContent = t('top.stats');
  btn.addEventListener('click', () => toggleStats());
});
