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
