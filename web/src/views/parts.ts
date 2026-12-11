import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, href, replaceParams, toId } from '../app';
import { searchParts } from '../search';
import { available, isLow, onOrder, qtyUnit, type Catalog } from '../state';
import { listOptions, treeOptions, val } from '../ui';

/** CSV of every part (same columns as `parts export --format csv`, so it can be re-imported). */
function exportCsv(c: Catalog): void {
  const cell = (v: string | number | bigint) => {
    const s = String(v);
    return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  const head = ['id', 'name', 'type', 'quantity', 'unit', 'location', 'manufacturer', 'mpn', 'value', 'package', 'min_quantity', 'description', 'datasheet_url', 'notes', 'available', 'on_order'];
  const rows = c.parts.map((p) => [
    p.id,
    p.name,
    c.types.pathName(p.partTypeId, '/'),
    p.quantity,
    p.unit,
    c.locations.pathName(p.locationId, '/'),
    c.manufacturerById.get(p.manufacturerId)?.name ?? '',
    p.mpn,
    p.value,
    p.package,
    p.minQuantity,
    p.description,
    p.datasheetUrl,
    p.notes,
    available(c, p),
    onOrder(c, p),
  ]);
  const text = [head, ...rows].map((r) => r.map(cell).join(',')).join('\r\n') + '\r\n';
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob(['\uFEFF' + text], { type: 'text/csv' }));
  a.download = `parts-${new Date().toISOString().slice(0, 10)}.csv`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

/**
 * Parts list. Filters live in the URL (`q`, `type`, `loc`, `mfr`, `low`) so a filtered view can be
 * bookmarked. Type/location filters are ids and include every descendant id. The search matches
 * name, part number, value, package, description, notes, manufacturer and type, like the CLI.
 */
export function partsView(c: Catalog, params: URLSearchParams): TemplateResult {
  const q = params.get('q') ?? '';
  const typeId = toId(params.get('type'));
  const locParam = params.get('loc') ?? '';
  const locId = toId(locParam);
  const mfrId = toId(params.get('mfr'));
  const low = params.get('low') === '1';
  const current = { q, type: typeId, loc: locParam === 'none' ? 'none' : locId, mfr: mfrId, low: low ? '1' : '' };
  const set = (patch: Partial<Record<keyof typeof current, string | bigint>>) => replaceParams({ ...current, ...patch });

  const typeIds = typeId ? c.types.descendants(typeId) : null;
  const locIds = locId ? c.locations.descendants(locId) : null;
  const rows = searchParts(
    c,
    q,
    c.parts.filter(
      (p) =>
        (!typeIds || typeIds.has(p.partTypeId)) &&
        (locParam === 'none' ? p.locationId === 0n : !locIds || locIds.has(p.locationId)) &&
        (!mfrId || p.manufacturerId === mfrId) &&
        (!low || isLow(c, p)),
    ),
  );
  const units = rows.reduce((n, p) => n + p.quantity, 0);
  const filtered = !!(q.trim() || typeId || locParam || mfrId || low);
  const lowCount = c.parts.filter((p) => isLow(c, p)).length;
  const specs = rows.some((p) => p.value || p.package);

  return html`
    <section>
      <div class="toolbar">
        <h1>Parts</h1>
        <div class="actions">
          <button title="Download every part as CSV (re-importable with: parts import)" @click=${() => exportCsv(c)}>Export CSV</button>
          <a class="button primary" href=${href('parts/new', { type: typeId, loc: locId, mfr: mfrId })}>+ New part</a>
        </div>
      </div>
      <div class="filters">
        <input type="search" placeholder="Search: name, part number, value (10k, 100nF), package…" .value=${live(q)} @input=${(e: Event) => set({ q: val(e) })} />
        <select title="Type" @change=${(e: Event) => set({ type: toId(val(e)) })}>
          ${treeOptions(c.types, typeId, { none: 'All types' })}
        </select>
        <select title="Location" @change=${(e: Event) => set({ loc: val(e) === 'none' ? 'none' : toId(val(e)) })}>
          <option value="0" .selected=${!locParam}>All locations</option>
          <option value="none" .selected=${locParam === 'none'}>(no location)</option>
          ${c.locations.flatten().map(
            ({ node, depth }) => html`<option value=${String(node.id)} .selected=${node.id === locId}>${'   '.repeat(depth)}${node.name}</option>`,
          )}
        </select>
        ${c.manufacturers.length || mfrId
          ? html`<select title="Manufacturer" @change=${(e: Event) => set({ mfr: toId(val(e)) })}>
              ${listOptions(c.manufacturers, mfrId, 'All manufacturers')}
            </select>`
          : nothing}
        ${lowCount || low
          ? html`<label class="check" title="Available + on order is below the part's minimum">
              <input type="checkbox" .checked=${low} @change=${(e: Event) => set({ low: (e.target as HTMLInputElement).checked ? '1' : '' })} /> Low stock (${lowCount})
            </label>`
          : nothing}
        ${filtered ? html`<a class="button" href=${href('parts')}>Clear</a>` : nothing}
      </div>
      <p class="muted small">${rows.length} part${rows.length === 1 ? '' : 's'} · ${units} unit${units === 1 ? '' : 's'}</p>
      ${rows.length
        ? html`<table class="list">
            <thead>
              <tr><th>Name</th>${specs ? html`<th class="hide-sm">Value</th><th class="hide-sm">Package</th>` : nothing}<th>Type</th><th class="hide-sm">Location</th><th class="num">Owned</th><th class="num">Avail.</th><th class="num hide-sm">On order</th></tr>
            </thead>
            <tbody>
              ${rows.map((p) => {
                const avail = available(c, p);
                return html`<tr>
                  <td>
                    <a href=${href(`parts/${p.id}`)}>${p.name}</a>
                    ${p.mpn ? html`<div class="muted small">${p.mpn}</div>` : nothing}
                  </td>
                  ${specs ? html`<td class="small hide-sm">${p.value}</td><td class="small hide-sm">${p.package}</td>` : nothing}
                  <td class="small">${c.types.pathName(p.partTypeId)}</td>
                  <td class="small hide-sm">${p.locationId ? c.locations.pathName(p.locationId) : html`<span class="muted">—</span>`}</td>
                  <td class="num nowrap">
                    <button class="tiny" title="One fewer" ?disabled=${p.quantity === 0}
                      @click=${() => act((conn) => conn.reducers.adjustPartQuantity({ id: p.id, delta: -1, note: '' }))}>−</button>
                    <span class="qty">${qtyUnit(p.quantity, p.unit)}</span>
                    <button class="tiny" title="One more" @click=${() => act((conn) => conn.reducers.adjustPartQuantity({ id: p.id, delta: 1, note: '' }))}>+</button>
                  </td>
                  <td class="num ${avail < 0 ? 'warn' : avail === 0 ? 'muted' : ''}">
                    ${avail}${isLow(c, p) ? html` <span class="badge low" title="Below the minimum of ${p.minQuantity} (counting units on order)">low</span>` : nothing}
                  </td>
                  <td class="num hide-sm">${onOrder(c, p) || html`<span class="muted">—</span>`}</td>
                </tr>`;
              })}
            </tbody>
          </table>`
        : html`<p class="empty">${c.parts.length ? 'No parts match these filters.' : 'No parts yet. Add your first one with “+ New part”.'}</p>`}
    </section>`;
}
