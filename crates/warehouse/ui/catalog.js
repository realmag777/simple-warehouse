'use strict';

/* Products and suppliers: the lists of the left column and their cards. */

const nameCompare = new Intl.Collator('es', { sensitivity: 'base', numeric: true });

registerView('products', {
  load: async () => [],
  searchModes: [['name', 'search.by_name'], ['ean', 'search.by_ean'], ['sku', 'search.by_sku'], ['supplier', 'search.by_supplier']],
  sorts: [['name', 'sort.name']],
  filters: ['all'],
  match: () => true,
  searchMatch: () => true,
  compare: () => (a, b) => nameCompare.compare(a.name, b.name),
  row: (p) => ({ name: p.name }),
  open: () => {},
  create: () => {},
  newLabel: 'list.new_products',
});

registerView('suppliers', {
  load: async () => [],
  searchModes: [['name', 'search.by_name']],
  sorts: [['name', 'sort.name']],
  filters: ['all'],
  match: () => true,
  searchMatch: () => true,
  compare: () => (a, b) => nameCompare.compare(a.name, b.name),
  row: (s) => ({ name: s.name }),
  open: () => {},
  create: () => {},
  newLabel: 'list.new_suppliers',
});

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
