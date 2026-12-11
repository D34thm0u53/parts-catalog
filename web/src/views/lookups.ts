import type { TemplateResult } from 'lit-html';

import { href } from '../app';
import { lookupEditor } from '../components/lookup-editor';
import { treeEditor } from '../components/tree-editor';
import type { Catalog } from '../state';

function countBy<T>(rows: T[], key: (r: T) => bigint): Map<bigint, number> {
  const out = new Map<bigint, number>();
  for (const r of rows) out.set(key(r), (out.get(key(r)) ?? 0) + 1);
  return out;
}

export function typesView(c: Catalog): TemplateResult {
  const direct = countBy(c.parts, (p) => p.partTypeId);
  return treeEditor({
    key: 'types',
    title: 'Part types',
    noun: 'type',
    hint: 'Types form a tree. Filtering the parts list by a type also shows parts of all its sub-types. Parts reference types by id, so renaming or moving a type never breaks anything.',
    tree: c.types,
    directParts: (id) => direct.get(id) ?? 0,
    partsHref: (id) => href('parts', { type: id }),
    create: (conn, d) => conn.reducers.createPartType({ name: d.name, parentId: d.parentId, description: d.description, sortOrder: d.sortOrder }),
    update: (conn, id, d) => conn.reducers.updatePartType({ id, name: d.name, parentId: d.parentId, description: d.description, sortOrder: d.sortOrder }),
    remove: (conn, id) => conn.reducers.deletePartType({ id }),
  });
}

export function locationsView(c: Catalog): TemplateResult {
  const direct = countBy(c.parts, (p) => p.locationId);
  return treeEditor({
    key: 'locations',
    title: 'Storage locations',
    noun: 'location',
    hint: 'Where parts are kept, e.g. Shelf A › Drawer 3 › Bin 12. Filtering by a location includes everything inside it.',
    tree: c.locations,
    directParts: (id) => direct.get(id) ?? 0,
    partsHref: (id) => href('parts', { loc: id }),
    create: (conn, d) => conn.reducers.createLocation({ name: d.name, parentId: d.parentId, description: d.description, sortOrder: d.sortOrder }),
    update: (conn, id, d) => conn.reducers.updateLocation({ id, name: d.name, parentId: d.parentId, description: d.description, sortOrder: d.sortOrder }),
    remove: (conn, id) => conn.reducers.deleteLocation({ id }),
  });
}

export function manufacturersView(c: Catalog): TemplateResult {
  const counts = countBy(c.parts, (p) => p.manufacturerId);
  return lookupEditor({
    key: 'manufacturers',
    title: 'Manufacturers',
    noun: 'manufacturer',
    hint: 'Optional maker of a part (Espressif, Arduino, onsemi, …).',
    rows: c.manufacturers,
    fields: [
      { key: 'name', label: 'Name' },
      { key: 'website', label: 'Website', type: 'url' },
    ],
    usage: (m) => ({ count: counts.get(m.id) ?? 0, href: href('parts', { mfr: m.id }) }),
    create: (conn, v) => conn.reducers.createManufacturer({ name: String(v.name), website: String(v.website) }),
    update: (conn, id, v) => conn.reducers.updateManufacturer({ id, name: String(v.name), website: String(v.website) }),
    remove: (conn, id) => conn.reducers.deleteManufacturer({ id }),
  });
}

export function statusesView(c: Catalog): TemplateResult {
  const counts = countBy(c.projects, (p) => p.projectStatusId);
  return lookupEditor({
    key: 'statuses',
    title: 'Project statuses',
    noun: 'status',
    hint: 'Lifecycle states for projects. Order controls how they are listed.',
    rows: c.statuses,
    fields: [
      { key: 'name', label: 'Name' },
      { key: 'sortOrder', label: 'Order', type: 'number' },
    ],
    usage: (s) => ({ count: counts.get(s.id) ?? 0, href: href('projects', { status: s.id }) }),
    create: (conn, v) => conn.reducers.createProjectStatus({ name: String(v.name), sortOrder: Number(v.sortOrder) }),
    update: (conn, id, v) => conn.reducers.updateProjectStatus({ id, name: String(v.name), sortOrder: Number(v.sortOrder) }),
    remove: (conn, id) => conn.reducers.deleteProjectStatus({ id }),
  });
}

export function suppliersView(c: Catalog): TemplateResult {
  const counts = countBy(c.orders, (o) => o.supplierId);
  return lookupEditor({
    key: 'suppliers',
    title: 'Suppliers',
    noun: 'supplier',
    hint: 'Where you buy parts (Mouser, DigiKey, AliExpress, …). Orders are placed with a supplier.',
    rows: c.suppliers,
    fields: [
      { key: 'name', label: 'Name' },
      { key: 'website', label: 'Website', type: 'url' },
    ],
    usage: (s) => ({ count: counts.get(s.id) ?? 0, href: href('orders', { status: 'all', supplier: s.id }) }),
    create: (conn, v) => conn.reducers.createSupplier({ name: String(v.name), website: String(v.website) }),
    update: (conn, id, v) => conn.reducers.updateSupplier({ id, name: String(v.name), website: String(v.website) }),
    remove: (conn, id) => conn.reducers.deleteSupplier({ id }),
  });
}
