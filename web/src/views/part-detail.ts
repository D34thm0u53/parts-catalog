import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, app, confirmDeleteAndRun, href, navigate, rerender, toId } from '../app';
import { focusOnce } from '../components/tree-editor';
import type { Part, PartUsage } from '../module_bindings/types';
import { available, type Catalog } from '../state';
import { listOptions, num, safeLink, treeOptions, val } from '../ui';

interface PartDraft {
  name: string;
  partTypeId: bigint;
  manufacturerId: bigint;
  locationId: bigint;
  mpn: string;
  description: string;
  quantity: number;
  datasheetUrl: string;
  notes: string;
}

let state: { key: string; seq: number; d: PartDraft } | null = null;
let usage = { projectId: 0n, quantity: 1, notes: '' };

const fromPart = (p: Part): PartDraft => ({
  name: p.name,
  partTypeId: p.partTypeId,
  manufacturerId: p.manufacturerId,
  locationId: p.locationId,
  mpn: p.mpn,
  description: p.description,
  quantity: p.quantity,
  datasheetUrl: p.datasheetUrl,
  notes: p.notes,
});

const blank = (from: { partTypeId: bigint; locationId: bigint; manufacturerId: bigint }): PartDraft => ({
  name: '',
  mpn: '',
  description: '',
  quantity: 1,
  datasheetUrl: '',
  notes: '',
  partTypeId: from.partTypeId,
  locationId: from.locationId,
  manufacturerId: from.manufacturerId,
});

export function partDetailView(c: Catalog, idParam: string, params: URLSearchParams): TemplateResult {
  const isNew = idParam === 'new';
  const part = isNew ? undefined : c.partById.get(toId(idParam));
  if (!isNew && !part) return html`<p class="empty">Part not found. <a href=${href('parts')}>Back to parts</a></p>`;

  if (!state || state.key !== idParam || state.seq !== app.navSeq) {
    state = {
      key: idParam,
      seq: app.navSeq,
      d: part
        ? fromPart(part)
        : blank({ partTypeId: toId(params.get('type')), locationId: toId(params.get('loc')), manufacturerId: toId(params.get('mfr')) }),
    };
    usage = { projectId: 0n, quantity: 1, notes: '' };
  }
  const d = state.d;
  const args = () => ({ ...d, quantity: Math.max(0, d.quantity) });

  const save = async (e: Event) => {
    e.preventDefault();
    const addAnother = (e as SubmitEvent).submitter?.dataset.another === '1';
    if (part) {
      await act((conn) => conn.reducers.updatePart({ id: part.id, ...args() }), 'Saved');
      return;
    }
    const ok = await act((conn) => conn.reducers.createPart(args()), `Added "${d.name.trim()}"`);
    if (!ok) return;
    if (addAnother) {
      // Keep the classification so a batch of similar parts is quick to enter.
      state!.d = blank(d);
      rerender();
      document.querySelector<HTMLInputElement>('#part-name')?.focus();
    } else {
      navigate(href('parts', { type: d.partTypeId }));
    }
  };

  const text = (key: 'name' | 'mpn' | 'datasheetUrl', e: Event) => (d[key] = val(e));
  const usages = part ? (c.usagesByPart.get(part.id) ?? []) : [];
  const avail = part ? available(c, part) : 0;

  return html`
    <section>
      <div class="toolbar">
        <h1>${part ? part.name : 'New part'}</h1>
        ${part
          ? html`<button class="danger" @click=${async () => {
              if (await confirmDeleteAndRun(`part "${part.name}"${usages.length ? ` (and its ${usages.length} project assignment(s))` : ''}`, (conn) => conn.reducers.deletePart({ id: part.id })))
                navigate(href('parts'));
            }}>Delete</button>`
          : nothing}
      </div>
      ${part
        ? html`<p class="muted small">
            ${c.types.pathName(part.partTypeId)}
            · ${part.quantity} owned · ${(c.usedByPart.get(part.id) ?? 0)} in projects ·
            <span class=${avail < 0 ? 'warn' : ''}>${avail} available</span>
            · updated ${part.updatedAt.toDate().toLocaleDateString()}
          </p>`
        : nothing}

      <form class="card grid-form" @submit=${save}>
        <label class="span2">Name
          <input id="part-name" required maxlength="200" .value=${live(d.name)} @input=${(e: Event) => text('name', e)} ${isNew ? focusOnce : nothing} />
        </label>
        <label>Type
          <select required @change=${(e: Event) => (d.partTypeId = toId(val(e)))}>
            ${d.partTypeId ? nothing : html`<option value="" selected disabled>Choose a type…</option>`}
            ${treeOptions(c.types, d.partTypeId)}
          </select>
        </label>
        <label>Quantity owned
          <input type="number" min="0" .value=${live(String(d.quantity))} @input=${(e: Event) => (d.quantity = num(e))} />
        </label>
        <label>Location
          <select @change=${(e: Event) => (d.locationId = toId(val(e)))}>${treeOptions(c.locations, d.locationId, { none: '(none)' })}</select>
        </label>
        <label>Manufacturer
          <select @change=${(e: Event) => (d.manufacturerId = toId(val(e)))}>${listOptions(c.manufacturers, d.manufacturerId, '(none)')}</select>
        </label>
        <label>Part number / model
          <input maxlength="200" .value=${live(d.mpn)} @input=${(e: Event) => text('mpn', e)} />
        </label>
        <label>Datasheet URL ${safeLink(d.datasheetUrl, '↗')}
          <input type="url" .value=${live(d.datasheetUrl)} @input=${(e: Event) => text('datasheetUrl', e)} />
        </label>
        <label class="span2">Description
          <textarea rows="2" .value=${live(d.description)} @input=${(e: Event) => (d.description = val(e))}></textarea>
        </label>
        <label class="span2">Notes
          <textarea rows="3" .value=${live(d.notes)} @input=${(e: Event) => (d.notes = val(e))}></textarea>
        </label>
        <div class="actions span2">
          <button type="submit" class="primary">${part ? 'Save' : 'Add part'}</button>
          ${part ? nothing : html`<button type="submit" data-another="1">Add &amp; add another</button>`}
          <a class="button" href=${href('parts')}>${part ? 'Back' : 'Cancel'}</a>
          ${c.types.size === 0 ? html`<span class="warn small">No types yet. <a href=${href('types')}>Create one first.</a></span>` : nothing}
        </div>
      </form>

      ${part ? usageSection(c, part.id, usages) : nothing}
    </section>`;
}

function usageSection(c: Catalog, partId: bigint, usages: PartUsage[]): TemplateResult {
  const add = async (e: Event) => {
    e.preventDefault();
    const project = c.projectById.get(usage.projectId);
    if (!project) return;
    const ok = await act(
      (conn) => conn.reducers.addPartUsage({ partId, projectId: project.id, quantity: Math.max(1, usage.quantity), notes: usage.notes }),
      `Added to "${project.name}"`,
    );
    if (ok) usage = { projectId: 0n, quantity: 1, notes: '' };
  };

  return html`
    <h2>Used in projects</h2>
    ${usages.length
      ? html`<table class="list">
          <thead><tr><th>Project</th><th class="hide-sm">Status</th><th class="num">Qty</th><th>Notes</th><th></th></tr></thead>
          <tbody>
            ${usages.map((u) => usageRow(c, u, c.projectById.get(u.projectId)?.name ?? `#${u.projectId}`, href(`projects/${u.projectId}`), c.statusById.get(c.projectById.get(u.projectId)?.projectStatusId ?? 0n)?.name ?? ''))}
          </tbody>
        </table>`
      : html`<p class="muted">Not used in any project.</p>`}
    ${c.projects.length
      ? html`<form class="card inline-form" @submit=${add}>
          <label class="grow">Add to project
            <select required @change=${(e: Event) => (usage.projectId = toId(val(e)))}>
              <option value="" .selected=${usage.projectId === 0n} disabled>Choose a project…</option>
              ${c.projects.map((p) => html`<option value=${String(p.id)} .selected=${p.id === usage.projectId}>${p.name}</option>`)}
            </select>
          </label>
          <label class="narrow">Qty <input type="number" min="1" .value=${live(String(usage.quantity))} @input=${(e: Event) => (usage.quantity = num(e))} /></label>
          <label class="grow">Notes <input .value=${live(usage.notes)} @input=${(e: Event) => (usage.notes = val(e))} /></label>
          <div class="actions"><button type="submit" class="primary">Add</button></div>
        </form>`
      : html`<p class="muted small"><a href=${href('projects/new')}>Create a project</a> to assign this part to it.</p>`}`;
}

/**
 * One editable usage row (shared with the project page). Quantity and notes save when the
 * field loses focus / Enter is pressed.
 */
export function usageRow(
  _c: Catalog,
  u: { id: bigint; quantity: number; notes: string },
  label: string,
  link: string,
  sub: string,
  extra: TemplateResult | typeof nothing = nothing,
): TemplateResult {
  const update = (quantity: number, notes: string) =>
    act((conn) => conn.reducers.updatePartUsage({ id: u.id, quantity, notes }), 'Saved');
  return html`<tr>
    <td><a href=${link}>${label}</a></td>
    <td class="hide-sm small">${sub}</td>
    ${extra}
    <td class="num">
      <input class="qty-input" type="number" min="1" .value=${live(String(u.quantity))}
        @change=${(e: Event) => {
          const q = num(e);
          if (q >= 1 && q !== u.quantity) update(q, u.notes);
        }} />
    </td>
    <td>
      <input class="notes-input" .value=${live(u.notes)} placeholder="—"
        @change=${(e: Event) => {
          if (val(e) !== u.notes) update(u.quantity, val(e));
        }} />
    </td>
    <td class="row-actions">
      <button class="small danger" @click=${() => act((conn) => conn.reducers.removePartUsage({ id: u.id }), `Removed from ${label}`)}>Remove</button>
    </td>
  </tr>`;
}
