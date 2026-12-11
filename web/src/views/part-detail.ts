import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, app, confirmDeleteAndRun, href, navigate, rerender, toId } from '../app';
import { focusOnce } from '../components/tree-editor';
import type { Part, PartUsage } from '../module_bindings/types';
import { available, isLow, lastPrice, money, onOrder, qtyUnit, reserved, type Catalog } from '../state';
import { listOptions, num, safeLink, treeOptions, val } from '../ui';
import { partOrdersSection } from './order-detail';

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
  value: string;
  package: string;
  unit: string;
  minQuantity: number;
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
  value: p.value,
  package: p.package,
  unit: p.unit,
  minQuantity: p.minQuantity,
});

const blank = (from: { partTypeId: bigint; locationId: bigint; manufacturerId: bigint; package?: string; unit?: string }): PartDraft => ({
  name: '',
  value: '',
  package: from.package ?? '',
  unit: from.unit ?? '',
  minQuantity: 0,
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
        : {
            ...blank({ partTypeId: toId(params.get('type')), locationId: toId(params.get('loc')), manufacturerId: toId(params.get('mfr')) }),
            // A part created for an order isn't owned yet: it arrives when the order is received.
            quantity: params.get('order') ? 0 : 1,
          },
    };
    usage = { projectId: 0n, quantity: 1, notes: '' };
  }
  const d = state.d;
  const args = () => ({ ...d, quantity: Math.max(0, d.quantity), minQuantity: Math.max(0, d.minQuantity) });

  const save = async (e: Event) => {
    e.preventDefault();
    const addAnother = (e as SubmitEvent).submitter?.dataset.another === '1';
    if (part) {
      await act((conn) => conn.reducers.updatePart({ id: part.id, ...args() }), 'Saved');
      return;
    }
    const ok = await act((conn) => conn.reducers.createPart(args()), `Added "${d.name.trim()}"`);
    if (!ok) return;
    const forOrder = toId(params.get('order'));
    if (forOrder && !addAnother) {
      // Back to the order with the new part (highest id with this name) preselected.
      const created = [...(app.conn?.db.part.iter() ?? [])]
        .filter((p) => p.name === d.name.trim())
        .reduce<Part | undefined>((best, p) => (!best || p.id > best.id ? p : best), undefined);
      navigate(href(`orders/${forOrder}`, { part: created?.id }));
    } else if (addAnother) {
      // Keep the classification so a batch of similar parts is quick to enter.
      state!.d = blank(d);
      rerender();
      document.querySelector<HTMLInputElement>('#part-name')?.focus();
    } else {
      navigate(href('parts', { type: d.partTypeId }));
    }
  };

  const text = (key: 'name' | 'mpn' | 'datasheetUrl' | 'value' | 'package' | 'unit', e: Event) => (d[key] = val(e));
  const mpn = d.mpn.trim().toLowerCase();
  const sameMpn = mpn ? c.parts.filter((p) => p.id !== part?.id && p.mpn.trim().toLowerCase() === mpn) : [];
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
            · ${qtyUnit(part.quantity, part.unit)} owned · ${(c.usedByPart.get(part.id) ?? 0)} reserved by projects ·
            <span class=${avail < 0 ? 'warn' : ''}>${avail} available</span>
            ${onOrder(c, part) ? html`· <strong>${onOrder(c, part)} on order</strong>` : nothing}
            ${isLow(c, part) ? html`· <span class="badge low">below minimum of ${part.minQuantity}</span>` : nothing}
            ${lastPrice(c, part.id) ? html`· last paid ${money(lastPrice(c, part.id)!.price, lastPrice(c, part.id)!.currency)} each` : nothing}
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
          <input maxlength="200" .value=${live(d.mpn)} @input=${(e: Event) => (text('mpn', e), rerender())} />
          ${sameMpn.length
            ? html`<span class="hint">Already in the catalog as ${sameMpn.map((p, i) => html`${i ? ', ' : ''}<a href=${href(`parts/${p.id}`)}>${p.name}</a>`)}</span>`
            : nothing}
        </label>
        <label><span>Value <span class="small">· 10k, 100nF, 3.3V…</span></span>
          <input maxlength="200" .value=${live(d.value)} @input=${(e: Event) => text('value', e)} />
        </label>
        <label><span>Package / footprint <span class="small">· 0805, SOT-23, THT…</span></span>
          <input maxlength="200" .value=${live(d.package)} @input=${(e: Event) => text('package', e)} />
        </label>
        <label><span>Unit <span class="small">· blank = pieces; e.g. m for wire</span></span>
          <input maxlength="20" .value=${live(d.unit)} @input=${(e: Event) => text('unit', e)} />
        </label>
        <label><span>Minimum stock <span class="small">· 0 = none; flagged as low below this</span></span>
          <input type="number" min="0" .value=${live(String(d.minQuantity))} @input=${(e: Event) => (d.minQuantity = num(e))} />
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
          <a class="button" href=${params.get('order') && !part ? href(`orders/${params.get('order')}`) : href('parts')}>${part ? 'Back' : 'Cancel'}</a>
          ${c.types.size === 0 ? html`<span class="warn small">No types yet. <a href=${href('types')}>Create one first.</a></span>` : nothing}
        </div>
      </form>

      ${part ? usageSection(c, part.id, usages) : nothing}
      ${part ? partOrdersSection(c, part.id) : nothing}
      ${part ? historySection(c, part.id, part.unit) : nothing}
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
          <thead><tr><th>Project</th><th class="hide-sm">Status</th><th class="num">Built</th><th class="num">Qty</th><th>Notes</th><th></th></tr></thead>
          <tbody>
            ${usages.map((u) =>
              usageRow(
                c,
                u,
                c.projectById.get(u.projectId)?.name ?? `#${u.projectId}`,
                href(`projects/${u.projectId}`),
                c.statusById.get(c.projectById.get(u.projectId)?.projectStatusId ?? 0n)?.name ?? '',
                builtCell(u),
              ),
            )}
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

let adjust = { delta: 0, note: '' };
let showAllHistory = false;

/** Stock history (every change to the quantity owned) plus a "+/- with a note" form. */
function historySection(c: Catalog, partId: bigint, unit: string): TemplateResult {
  const moves = c.movementsByPart.get(partId) ?? [];
  const shown = showAllHistory ? moves : moves.slice(0, 10);
  const source = (reason: string, refId: bigint): TemplateResult | typeof nothing => {
    if (reason === 'received' || reason === 'unreceived') {
      for (const lines of c.linesByOrder.values()) {
        const l = lines.find((x) => x.id === refId);
        if (l) return html`<a href=${href(`orders/${l.purchaseOrderId}`)}>order</a>`;
      }
    }
    if (reason === 'built' || reason === 'unbuilt') {
      for (const list of c.usagesByPart.values()) {
        const u = list.find((x) => x.id === refId);
        const pr = u && c.projectById.get(u.projectId);
        if (pr) return html`<a href=${href(`projects/${pr.id}`)}>${pr.name}</a>`;
      }
    }
    return nothing;
  };
  const submit = async (e: Event) => {
    e.preventDefault();
    if (!adjust.delta) return;
    const { delta, note } = adjust;
    if (await act((conn) => conn.reducers.adjustPartQuantity({ id: partId, delta, note }), `${delta > 0 ? '+' : ''}${delta} recorded`)) adjust = { delta: 0, note: '' };
  };
  return html`
    <h2>Stock history</h2>
    <form class="card inline-form" @submit=${submit}>
      <label class="narrow">Change <input type="number" placeholder="+10 / -2" .value=${live(adjust.delta ? String(adjust.delta) : '')} @input=${(e: Event) => (adjust.delta = num(e))} /></label>
      <label class="grow">Note <input placeholder="Bought at the market, used for repairs…" .value=${live(adjust.note)} @input=${(e: Event) => (adjust.note = val(e))} /></label>
      <div class="actions"><button type="submit" class="primary">Record</button></div>
    </form>
    ${moves.length
      ? html`<table class="list">
          <thead><tr><th>When</th><th class="num">Change</th><th class="num">Owned</th><th>Reason</th><th>Note</th></tr></thead>
          <tbody>
            ${shown.map(
              (m) => html`<tr>
                <td class="small nowrap">${m.at.toDate().toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}</td>
                <td class="num ${m.delta < 0n ? 'warn' : 'ok-text'}">${m.delta > 0n ? '+' : ''}${m.delta}</td>
                <td class="num">${qtyUnit(m.quantityAfter, unit)}</td>
                <td class="small"><span class="history-reason">${m.reason}</span> ${source(m.reason, m.refId)}</td>
                <td class="small">${m.note}</td>
              </tr>`,
            )}
          </tbody>
        </table>
        ${moves.length > shown.length ? html`<button class="small" @click=${() => ((showAllHistory = true), rerender())}>Show all ${moves.length}</button>` : nothing}`
      : html`<p class="muted">No recorded changes yet.</p>`}`;
}

/**
 * "Built" cell for a usage: units used up so far, with buttons to build the rest (take them out
 * of stock) or undo the build (put them back).
 */
export function builtCell(u: PartUsage): TemplateResult {
  const left = reserved(u);
  return html`<td class="num nowrap">
    <span class=${u.consumed ? (left ? '' : 'ok-text') : 'muted'} title="Units used up by building the project">${u.consumed}/${u.quantity}</span>
    ${left
      ? html`<button class="tiny" title="Built: take the remaining ${left} out of stock"
          @click=${() => act((conn) => conn.reducers.consumePartUsage({ id: u.id, quantity: left }), `Used up ${left}`)}>✓</button>`
      : nothing}
    ${u.consumed
      ? html`<button class="tiny" title="Undo: put the ${u.consumed} used-up unit(s) back into stock"
          @click=${() => act((conn) => conn.reducers.unconsumePartUsage({ id: u.id, quantity: u.consumed }), `Put back ${u.consumed}`)}>↶</button>`
      : nothing}
  </td>`;
}

/**
 * One editable usage row (shared with the project page). Quantity and notes save when the
 * field loses focus / Enter is pressed.
 */
export function usageRow(
  _c: Catalog,
  u: { id: bigint; quantity: number; consumed: number; notes: string },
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
      <input class="qty-input" type="number" min=${Math.max(1, u.consumed)} .value=${live(String(u.quantity))}
        @change=${(e: Event) => {
          const q = num(e);
          if (q >= Math.max(1, u.consumed) && q !== u.quantity) update(q, u.notes);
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
