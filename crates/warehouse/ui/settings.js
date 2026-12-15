'use strict';

/* Ajustes: one modal with tabs, as in Sparta. Each tab registers itself
 * with registerSettings(key, labelKey, render); the order of registration
 * is the order of the tabs. */

const SETTINGS_SECTIONS = [];

function registerSettings(key, labelKey, render) {
  SETTINGS_SECTIONS.push({ key, labelKey, render });
}

function openSettings(sectionKey) {
  const content = h('div', { class: 'set-content' });
  const nav = h('div', { class: 'set-nav' });
  const show = (key) => {
    const section = SETTINGS_SECTIONS.find((s) => s.key === key) || SETTINGS_SECTIONS[0];
    nav.querySelectorAll('button').forEach((b) => b.classList.toggle('active', b.dataset.key === section.key));
    setChildren(content, h('p', null, t('app.loading')));
    Promise.resolve(section.render(content, () => show(section.key))).catch(showError);
  };
  for (const section of SETTINGS_SECTIONS) {
    nav.append(h('button', { type: 'button', dataset: { key: section.key }, onclick: () => show(section.key) }, t(section.labelKey)));
  }
  openModal({
    title: t('set.title'),
    wide: true,
    body: h('div', { class: 'set' }, nav, content),
    onClose: async () => {
      // Categories, payment methods and rules change lists and screens.
      await reloadList().catch(showError);
      await loadOverview();
      renderPane();
    },
  });
  show(sectionKey || SETTINGS_SECTIONS[0].key);
}

// A label / control grid row.
function kvRow(labelKey, control, helpKey) {
  return [
    h('span', { class: 'k' }, t(labelKey)),
    h('div', { class: 'kv-ctl' }, control, helpKey ? h('span', { class: 'set-help' }, t(helpKey)) : null),
  ];
}

// ---------------------------------------------------------------- General

registerSettings('general', 'set.general', async (box, reload) => {
  const data = await api('GET', '/api/settings/general');
  const name = h('input', { type: 'text', class: 'grow', value: data.club_name });
  const port = h('input', { type: 'number', class: 'narrow-num', min: '1024', max: '65535', value: String(data.port) });
  const autostart = h('input', { type: 'checkbox', checked: data.autostart });
  const language = h('select', null, S.boot.languages.map((lang) => h('option', { value: lang.code }, lang.name)));
  language.value = S.boot.language;
  language.addEventListener('change', async () => {
    try {
      await api('PUT', '/api/language', { code: language.value });
      // Every text on screen changes: start the interface again.
      location.reload();
    } catch (err) {
      language.value = S.boot.language;
      showError(err);
    }
  });
  const logoFile = h('input', { type: 'file', accept: 'image/png,image/jpeg,image/svg+xml,image/webp', hidden: true });
  logoFile.addEventListener('change', async () => {
    const file = logoFile.files[0];
    if (!file) return;
    try {
      await api('POST', '/api/settings/logo', undefined, file);
      $('brandLogo').src = 'logo?' + Date.now();
      toastOk(t('set.logo_saved'));
      reload();
    } catch (err) { showError(err); }
  });
  const save = async () => {
    try {
      const res = await api('PUT', '/api/settings/general', {
        club_name: name.value, port: Number(port.value), autostart: autostart.checked,
      });
      S.boot.club_name = res.club_name;
      $('clubName').textContent = res.club_name;
      document.title = t('app.title') + ' · ' + res.club_name + ' ' + S.boot.version;
      toastOk(res.restart ? t('set.saved_restart') : t('app.saved'));
    } catch (err) { showError(err); }
  };
  setChildren(box,
    h('div', { class: 'kv' },
      kvRow('set.club_name', name),
      kvRow('set.logo', h('span', { class: 'logo-line' },
        h('img', { class: 'brand-icon', src: 'logo?' + Date.now(), alt: '' }),
        h('button', { class: 'btn small', type: 'button', onclick: () => logoFile.click() }, t('set.logo_change')),
        logoFile), 'set.logo_help'),
      kvRow('set.language', language),
      kvRow('set.port', port, 'set.port_help'),
      kvRow('set.autostart', h('label', { class: 'check' }, autostart, t('set.autostart_on')))),
    h('div', { class: 'set-actions' }, h('button', { class: 'btn primary', type: 'button', onclick: save }, t('app.save'))),
    h('p', { class: 'set-help' }, t('set.version', { v: S.boot.version })));
});

// ---------------------------------------------------------------- Empresa

registerSettings('company', 'set.company', async (box) => {
  const data = await api('GET', '/api/settings/company');
  const fields = ['name', 'address', 'phone', 'email', 'nif'];
  const inputs = {};
  for (const f of fields) inputs[f] = h('input', { type: 'text', class: 'grow', value: data[f] || '' });
  const save = async () => {
    const body = {};
    for (const f of fields) body[f] = inputs[f].value;
    try { await api('PUT', '/api/settings/company', body); toastOk(t('app.saved')); } catch (err) { showError(err); }
  };
  setChildren(box,
    h('p', { class: 'set-help' }, t('set.company_help')),
    h('div', { class: 'kv' }, fields.map((f) => kvRow('set.company_' + f, inputs[f], f === 'nif' ? 'set.optional' : null))),
    h('div', { class: 'set-actions' }, h('button', { class: 'btn primary', type: 'button', onclick: save }, t('app.save'))));
});

// ----------------------------------------------------------------- Ventas

registerSettings('sales', 'set.sales', async (box) => {
  const data = await api('GET', '/api/settings/sales');
  const methods = ['cash', 'card', 'bizum', 'other'];
  const toggles = {};
  for (const m of methods) toggles[m] = h('input', { type: 'checkbox', checked: data[m] });
  const prefix = h('input', { type: 'text', class: 'narrow-num', value: data.prefix, maxlength: '6' });
  const first = h('input', { type: 'number', class: 'narrow-num', min: '1', value: String(data.first_number) });
  const save = async () => {
    const body = { prefix: prefix.value, first_number: Number(first.value) || 1 };
    for (const m of methods) body[m] = toggles[m].checked;
    try { await api('PUT', '/api/settings/sales', body); toastOk(t('app.saved')); } catch (err) { showError(err); }
  };
  setChildren(box,
    h('div', { class: 'kv' },
      kvRow('set.sales_methods', h('span', { class: 'method-toggles' },
        methods.map((m) => h('label', { class: 'check' }, toggles[m], t('pay.' + m))))),
      kvRow('set.sales_prefix', prefix, 'set.sales_prefix_help'),
      kvRow('set.sales_first', first, 'set.sales_first_help')),
    h('div', { class: 'set-actions' }, h('button', { class: 'btn primary', type: 'button', onclick: save }, t('app.save'))));
});

// ------------------------------------------------------------------ Stock

registerSettings('stock', 'set.stock', async (box) => {
  const data = await api('GET', '/api/settings/stock');
  const minStock = h('input', { type: 'number', class: 'narrow-num', min: '0', value: String(data.default_min_stock) });
  const expiring = h('input', { type: 'number', class: 'narrow-num', min: '1', value: String(data.expiring_days) });
  const idle = h('input', { type: 'number', class: 'narrow-num', min: '1', value: String(data.idle_days) });
  const sell = h('select', null,
    h('option', { value: 'yes' }, t('set.sell_yes')),
    h('option', { value: 'no' }, t('set.sell_no')));
  sell.value = data.sell_without_stock ? 'yes' : 'no';
  const save = async () => {
    try {
      await api('PUT', '/api/settings/stock', {
        default_min_stock: Number(minStock.value) || 0,
        expiring_days: Number(expiring.value) || 30,
        idle_days: Number(idle.value) || 90,
        sell_without_stock: sell.value === 'yes',
      });
      await loadCatalog();
      toastOk(t('app.saved'));
    } catch (err) { showError(err); }
  };
  setChildren(box,
    h('div', { class: 'kv' },
      kvRow('set.stock_min', minStock, 'set.stock_min_help'),
      kvRow('set.stock_expiring', expiring, 'set.days'),
      kvRow('set.stock_idle', idle, 'set.days'),
      kvRow('set.stock_sell', sell)),
    h('div', { class: 'set-actions' }, h('button', { class: 'btn primary', type: 'button', onclick: save }, t('app.save'))));
});

// ------------------------------------------------------------- Categorías

registerSettings('categories', 'set.categories', async (box, reload) => {
  const data = await api('GET', '/api/categories');
  const add = h('input', { type: 'text', class: 'grow', placeholder: t('set.category_new') });
  const create = async () => {
    try { await api('POST', '/api/categories', { name: add.value }); await loadCatalog(); reload(); } catch (err) { showError(err); }
  };
  add.addEventListener('keydown', (e) => { if (e.key === 'Enter') create(); });
  const line = (c, index) => {
    const name = h('input', { type: 'text', class: 'grow', value: c.name });
    const rename = async () => {
      try { await api('PUT', '/api/categories/' + c.id, { name: name.value }); await loadCatalog(); toastOk(t('app.saved')); } catch (err) { showError(err); }
    };
    const move = async (delta) => {
      try { await api('POST', '/api/categories/' + c.id + '/move', { delta }); await loadCatalog(); reload(); } catch (err) { showError(err); }
    };
    const remove = async () => {
      const yes = await confirmModal(t('set.category_delete'), t('set.category_delete_text', { name: c.name, n: c.products }), t('app.delete'));
      if (!yes) return;
      try { await api('DELETE', '/api/categories/' + c.id); await loadCatalog(); reload(); } catch (err) { showError(err); }
    };
    name.addEventListener('keydown', (e) => { if (e.key === 'Enter') rename(); });
    return h('div', { class: 'set-line' },
      h('button', { class: 'btn small', type: 'button', disabled: index === 0, title: t('set.move_up'), onclick: () => move(-1) }, '↑'),
      h('button', { class: 'btn small', type: 'button', disabled: index === data.categories.length - 1, title: t('set.move_down'), onclick: () => move(1) }, '↓'),
      name,
      h('span', { class: 'used' }, t('set.category_products', { n: c.products })),
      h('button', { class: 'btn small', type: 'button', onclick: rename }, t('app.save')),
      h('button', { class: 'btn small danger', type: 'button', onclick: remove }, t('app.delete')));
  };
  setChildren(box,
    h('div', { class: 'set-scroll' }, data.categories.map(line)),
    h('hr'),
    h('div', { class: 'set-line' }, add, h('button', { class: 'btn small', type: 'button', onclick: create }, t('app.add'))));
});
