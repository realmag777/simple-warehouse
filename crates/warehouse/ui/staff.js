'use strict';

/* "Personal": what the people of the gym take (a bottle of water, a bar).
 * Somebody taps their name, scans what they take and presses "Apuntar".
 * Each person has a folder: what they took this month, at sale price and at
 * cost. Behind it, every record is an adjustment "consumo" in the person's
 * name (stock goes down, sales are not touched). */

// Month names of the folder (stats.js has its own short monthLabel).
const MONTH_NAMES = {
  es: ['Enero', 'Febrero', 'Marzo', 'Abril', 'Mayo', 'Junio', 'Julio', 'Agosto', 'Septiembre', 'Octubre', 'Noviembre', 'Diciembre'],
  en: ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'],
};

function staffMonthLabel(month) {
  const [y, m] = month.split('-').map(Number);
  return (MONTH_NAMES[S.boot.language] || MONTH_NAMES.es)[m - 1] + ' ' + y;
}

function staffShiftMonth(month, delta) {
  const [y, m] = month.split('-').map(Number);
  const d = new Date(y, m - 1 + delta, 1);
  return d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0');
}

window.openStaff = function openStaff() {
  return showPane({ kind: 'staff', month: S.boot.today.slice(0, 7), personId: null, lines: [], people: null, taken: null });
};

async function loadStaff(pane) {
  const res = await api('GET', '/api/people?month=' + pane.month);
  pane.people = res.people;
  if (pane.personId && !pane.people.some((p) => p.id === pane.personId)) pane.personId = null;
  pane.taken = pane.personId ? (await api('GET', '/api/people/' + pane.personId + '/taken?month=' + pane.month)).taken : null;
}

async function addPerson(pane) {
  const name = await promptModal(t('staff.add_title'), t('staff.name'), '', true);
  if (!name) return;
  try {
    const res = await api('POST', '/api/people', { name });
    pane.personId = res.id;
    pane.people = null;
    renderPane();
  } catch (err) { showError(err); }
}

async function editPerson(pane, person, changes) {
  try {
    await api('PUT', '/api/people/' + person.id, { name: person.name, active: person.active, ...changes });
    pane.people = null;
    renderPane();
  } catch (err) { showError(err); }
}

async function recordTaken(pane) {
  const person = pane.people.find((p) => p.id === pane.personId);
  if (!person || !pane.lines.length) return;
  try {
    await api('POST', '/api/documents', {
      kind: 'adjustment', reason: 'consumo', person_id: person.id, date: S.boot.today,
      lines: pane.lines.map((l) => ({ product_id: l.product_id, qty: -l.qty })),
    });
    const units = pane.lines.reduce((s, l) => s + l.qty, 0);
    pane.lines = [];
    pane.month = S.boot.today.slice(0, 7);
    pane.people = null;
    toastOk(t('staff.saved', { name: person.name, units: qtyText(units) }));
    await loadCatalog();
    await reloadList();
    await loadOverview();
    renderPane();
  } catch (err) { showError(err); }
}

registerPane('staff', {
  dirty: (pane) => pane.lines.length > 0,
  async leave(pane) {
    if (!pane.lines.length) return true;
    return confirmModal(t('card.unsaved_title'), t('staff.leave_text'), t('edit.discard'));
  },
  async render(pane, el) {
    if (!pane.people) await loadStaff(pane);
    if (S.pane !== pane) return;
    const person = pane.people.find((p) => p.id === pane.personId) || null;

    const personButton = (p) => h('button', {
      class: 'person' + (p.id === pane.personId ? ' on' : '') + (p.active ? '' : ' dim'),
      type: 'button',
      onclick: () => {
        if (pane.lines.length && pane.personId !== p.id) { toast(t('staff.finish_first'), true); return; }
        pane.personId = p.id; pane.taken = null; pane.people = null; renderPane();
      },
    },
    h('span', { class: 'person-name' }, p.name),
    h('span', { class: 'person-sum' }, p.units ? t('staff.month_short', { n: qtyText(p.units), value: money(p.value_cents) }) : t('staff.nothing_short')));

    const people = pane.people.filter((p) => p.active || p.id === pane.personId);
    const head = h('div', { class: 'card-head' },
      h('span', { class: 'avatar doc big staff' }, '☺'),
      h('div', { class: 'card-title' }, h('h1', null, t('staff.title')), h('div', { class: 'meta' }, h('span', { class: 'muted' }, t('staff.help')))),
      h('div', { class: 'card-actions' }, h('button', { class: 'btn', type: 'button', onclick: () => addPerson(pane) }, t('staff.add'))));

    const grid = h('div', { class: 'panel staff-people' },
      people.length ? h('div', { class: 'person-grid' }, people.map(personButton)) : h('p', { class: 'muted big-hint' }, t('staff.none')));

    const parts = [head, grid];
    if (person) {
      if (person.active) {
        const picker = productPicker((product, unknownCode) => {
          if (!product) { toast(t('scan.unknown', { code: unknownCode }), true); return; }
          const line = pane.lines.find((l) => l.product_id === product.id);
          if (line) line.qty += 1; else pane.lines.push({ product_id: product.id, qty: 1 });
          pane.lastAdded = product.id;
          renderPane();
        }, t('staff.scan_hint'));
        const rows = pane.lines.map((line, index) => {
          const p = productById(line.product_id) || { name: '#' + line.product_id, variant: '', price_cents: 0, stock: 0, sku: '' };
          const minus = h('button', { class: 'step', type: 'button', onclick: () => { if (line.qty > 1) { line.qty -= 1; renderPane(); } } }, '−');
          const plus = h('button', { class: 'step', type: 'button', onclick: () => { line.qty += 1; renderPane(); } }, '+');
          return h('tr', { class: line.product_id === pane.lastAdded ? 'just-added' : '' },
            h('td', null, productTitle(p), h('div', { class: 'muted small' }, stockText(p.stock))),
            h('td', { class: 'num nowrap' }, minus, h('span', { class: 'qty-show' }, qtyText(line.qty)), plus),
            h('td', { class: 'num' }, money(line.qty * p.price_cents)),
            h('td', null, h('button', { class: 'icon-x', type: 'button', title: t('edit.remove_line'), onclick: () => { pane.lines.splice(index, 1); renderPane(); } }, '×')));
        });
        parts.push(h('div', { class: 'panel staff-take' },
          h('h2', null, t('staff.takes', { name: person.name })),
          picker,
          pane.lines.length
            ? h('table', { class: 'tbl' },
              h('thead', null, h('tr', null, h('th', null, t('lines.product')), h('th', { class: 'num' }, t('lines.qty')), h('th', { class: 'num' }, t('staff.value')), h('th'))),
              h('tbody', null, rows))
            : null,
          h('button', { class: 'btn primary record', type: 'button', disabled: !pane.lines.length, onclick: () => recordTaken(pane) }, t('staff.record'))));
        setTimeout(() => { if (S.pane === pane && !S.modals.length) picker.field.focus(); }, 0);
      }

      const taken = pane.taken || [];
      const units = taken.reduce((s, x) => s + x.qty, 0);
      const value = taken.reduce((s, x) => s + x.qty * x.unit_price_cents, 0);
      const cost = taken.reduce((s, x) => s + x.qty * x.unit_cost_cents, 0);
      parts.push(h('div', { class: 'panel staff-folder' },
        h('div', { class: 'folder-head' },
          h('h2', null, t('staff.folder', { name: person.name })),
          h('div', { class: 'month-switch' },
            h('button', { class: 'btn small', type: 'button', onclick: () => { pane.month = staffShiftMonth(pane.month, -1); pane.people = null; renderPane(); } }, '‹'),
            h('span', { class: 'month' }, staffMonthLabel(pane.month)),
            h('button', { class: 'btn small', type: 'button', disabled: pane.month >= S.boot.today.slice(0, 7), onclick: () => { pane.month = staffShiftMonth(pane.month, 1); pane.people = null; renderPane(); } }, '›'))),
        taken.length
          ? h('div', { class: 'scroll folder-scroll' }, h('table', { class: 'tbl' },
            h('thead', null, h('tr', null, h('th', null, t('staff.when')), h('th', null, t('lines.product')), h('th', { class: 'num' }, t('lines.qty')), h('th', { class: 'num' }, t('staff.value')))),
            h('tbody', null, taken.map((x) => h('tr', { class: 'clickable', onclick: () => showDocument(x.document_id) },
              h('td', { class: 'nowrap' }, formatDate(x.date) + (x.time ? ' ' + x.time : '')),
              h('td', null, x.name + (x.variant ? ' · ' + x.variant : '')),
              h('td', { class: 'num' }, qtyText(x.qty)),
              h('td', { class: 'num' }, money(x.qty * x.unit_price_cents)))))))
          : h('p', { class: 'muted' }, t('staff.folder_empty')),
        taken.length ? h('div', { class: 'doc-total' },
          h('span', { class: 'muted' }, t('staff.at_cost', { cost: money(cost) })),
          h('b', null, t('staff.month_total', { n: qtyText(units), value: money(value) }))) : null,
        h('div', { class: 'folder-actions' },
          h('button', { class: 'btn small', type: 'button', onclick: async () => {
            const name = await promptModal(t('staff.rename'), t('staff.name'), person.name, true);
            if (name) editPerson(pane, person, { name });
          } }, t('staff.rename')),
          person.active
            ? h('button', { class: 'btn small', type: 'button', onclick: async () => {
              if (await confirmModal(t('staff.deactivate'), t('staff.deactivate_text', { name: person.name }), t('staff.deactivate'))) editPerson(pane, person, { active: false });
            } }, t('staff.deactivate'))
            : h('button', { class: 'btn small', type: 'button', onclick: () => editPerson(pane, person, { active: true }) }, t('staff.activate')))));
    } else if (people.length) {
      parts.push(h('div', { class: 'panel' }, h('p', { class: 'muted big-hint' }, t('staff.pick_person'))));
    }
    const inactive = pane.people.filter((p) => !p.active && p.id !== pane.personId);
    if (inactive.length) {
      parts.push(h('div', { class: 'staff-inactive muted small' }, t('staff.inactive_list') + ' ',
        inactive.map((p) => h('button', { class: 'link', type: 'button', onclick: () => { pane.personId = p.id; pane.people = null; renderPane(); } }, p.name))));
    }
    setChildren(el, h('div', { class: 'card staff' }, ...parts));
  },
});

STARTUP.push(async () => {
  const btn = $('staffBtn');
  btn.textContent = t('top.staff');
  btn.title = t('top.staff') + ' (F4)';
  btn.hidden = false;
  btn.addEventListener('click', () => openStaff());
  KEYS.F4 = () => openStaff();
});
