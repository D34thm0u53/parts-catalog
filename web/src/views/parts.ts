import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, href, replaceParams, toId } from '../app';
import { available, type Catalog } from '../state';
import { listOptions, treeOptions, val } from '../ui';

/**
 * Parts list. Filters live in the URL (`q`, `type`, `loc`, `mfr`) so a filtered view can be
 * bookmarked. Type/location filters are ids and include every descendant id.
 */
export function partsView(c: Catalog, params: URLSearchParams): TemplateResult {
  const q = params.get('q') ?? '';
  const typeId = toId(params.get('type'));
  const locParam = params.get('loc') ?? '';
  const locId = toId(locParam);
  const mfrId = toId(params.get('mfr'));
  const current = { q, type: typeId, loc: locParam === 'none' ? 'none' : locId, mfr: mfrId };
  const set = (patch: Partial<Record<keyof typeof current, string | bigint>>) => replaceParams({ ...current, ...patch });

  const typeIds = typeId ? c.types.descendants(typeId) : null;
  const locIds = locId ? c.locations.descendants(locId) : null;
  const needle = q.trim().toLowerCase();
  const rows = c.parts.filter(
    (p) =>
      (!typeIds || typeIds.has(p.partTypeId)) &&
      (locParam === 'none' ? p.locationId === 0n : !locIds || locIds.has(p.locationId)) &&
      (!mfrId || p.manufacturerId === mfrId) &&
      (!needle || p.name.toLowerCase().includes(needle) || p.mpn.toLowerCase().includes(needle)),
  );
  const units = rows.reduce((n, p) => n + p.quantity, 0);
  const filtered = !!(needle || typeId || locParam || mfrId);

  return html`
    <section>
      <div class="toolbar">
        <h1>Parts</h1>
        <a class="button primary" href=${href('parts/new', { type: typeId, loc: locId, mfr: mfrId })}>+ New part</a>
      </div>
      <div class="filters">
        <input type="search" placeholder="Search name or part number…" .value=${live(q)} @input=${(e: Event) => set({ q: val(e) })} />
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
        ${filtered ? html`<a class="button" href=${href('parts')}>Clear</a>` : nothing}
      </div>
      <p class="muted small">${rows.length} part${rows.length === 1 ? '' : 's'} · ${units} unit${units === 1 ? '' : 's'}</p>
      ${rows.length
        ? html`<table class="list">
            <thead>
              <tr><th>Name</th><th>Type</th><th class="hide-sm">Location</th><th class="num">Owned</th><th class="num">Avail.</th></tr>
            </thead>
            <tbody>
              ${rows.map((p) => {
                const avail = available(c, p);
                return html`<tr>
                  <td>
                    <a href=${href(`parts/${p.id}`)}>${p.name}</a>
                    ${p.mpn ? html`<div class="muted small">${p.mpn}</div>` : nothing}
                  </td>
                  <td class="small">${c.types.pathName(p.partTypeId)}</td>
                  <td class="small hide-sm">${p.locationId ? c.locations.pathName(p.locationId) : html`<span class="muted">—</span>`}</td>
                  <td class="num nowrap">
                    <button class="tiny" title="One fewer" ?disabled=${p.quantity === 0}
                      @click=${() => act((conn) => conn.reducers.adjustPartQuantity({ id: p.id, delta: -1 }))}>−</button>
                    <span class="qty">${p.quantity}</span>
                    <button class="tiny" title="One more" @click=${() => act((conn) => conn.reducers.adjustPartQuantity({ id: p.id, delta: 1 }))}>+</button>
                  </td>
                  <td class="num ${avail < 0 ? 'warn' : avail === 0 ? 'muted' : ''}">${avail}</td>
                </tr>`;
              })}
            </tbody>
          </table>`
        : html`<p class="empty">${c.parts.length ? 'No parts match these filters.' : 'No parts yet. Add your first one with “+ New part”.'}</p>`}
    </section>`;
}
