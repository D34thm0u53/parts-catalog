import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, app, confirmDeleteAndRun, flash, href, navigate, rerender, toId } from '../app';
import { focusOnce } from '../components/tree-editor';
import type { Part } from '../module_bindings/types';
import { matchRequirement, parseRequirements, searchParts, type Requirement } from '../search';
import { available, lastPrice, money, onOrder, reserved, type Catalog } from '../state';
import { listOptions, num, safeLink, treeOptions, val } from '../ui';
import { builtCell, usageRow } from './part-detail';

interface ProjectDraft {
  name: string;
  projectStatusId: bigint;
  description: string;
  url: string;
}

let state: { key: string; seq: number; d: ProjectDraft } | null = null;
let picker = { search: '', typeId: 0n, partId: 0n, quantity: 1, notes: '' };

export function projectDetailView(c: Catalog, idParam: string, params: URLSearchParams): TemplateResult {
  const isNew = idParam === 'new';
  const project = isNew ? undefined : c.projectById.get(toId(idParam));
  if (!isNew && !project) return html`<p class="empty">Project not found. <a href=${href('projects')}>Back to projects</a></p>`;

  if (!state || state.key !== idParam || state.seq !== app.navSeq) {
    state = {
      key: idParam,
      seq: app.navSeq,
      d: project
        ? { name: project.name, projectStatusId: project.projectStatusId, description: project.description, url: project.url }
        : { name: '', projectStatusId: toId(params.get('status')) || (c.statuses[0]?.id ?? 0n), description: '', url: '' },
    };
    picker = { search: '', typeId: 0n, partId: 0n, quantity: 1, notes: '' };
  }
  const d = state.d;

  const save = async (e: Event) => {
    e.preventDefault();
    if (project) {
      await act((conn) => conn.reducers.updateProject({ id: project.id, ...d }), 'Saved');
    } else if (await act((conn) => conn.reducers.createProject(d), `Created "${d.name.trim()}"`)) {
      navigate(href('projects'));
    }
  };

  return html`
    <section>
      <div class="toolbar">
        <h1>${project ? project.name : 'New project'}</h1>
        ${project
          ? html`<button class="danger" @click=${async () => {
              if (await confirmDeleteAndRun(`project "${project.name}" (parts are kept)`, (conn) => conn.reducers.deleteProject({ id: project.id })))
                navigate(href('projects'));
            }}>Delete</button>`
          : nothing}
      </div>
      <form class="card grid-form" @submit=${save}>
        <label>Name
          <input required maxlength="200" .value=${live(d.name)} @input=${(e: Event) => (d.name = val(e))} ${isNew ? focusOnce : nothing} />
        </label>
        <label>Status
          <select @change=${(e: Event) => (d.projectStatusId = toId(val(e)))}>${listOptions(c.statuses, d.projectStatusId, '(none)')}</select>
        </label>
        <label class="span2">Link (repo, notes…) ${safeLink(d.url, '↗')}
          <input type="url" .value=${live(d.url)} @input=${(e: Event) => (d.url = val(e))} />
        </label>
        <label class="span2">Description
          <textarea rows="3" .value=${live(d.description)} @input=${(e: Event) => (d.description = val(e))}></textarea>
        </label>
        <div class="actions span2">
          <button type="submit" class="primary">${project ? 'Save' : 'Create project'}</button>
          <a class="button" href=${href('projects')}>${project ? 'Back' : 'Cancel'}</a>
        </div>
      </form>
      ${project ? partsSection(c, project.id) : nothing}
    </section>`;
}

function partsSection(c: Catalog, projectId: bigint): TemplateResult {
  const usages = [...(c.usagesByProject.get(projectId) ?? [])].sort((a, b) =>
    (c.partById.get(a.partId)?.name ?? '').localeCompare(c.partById.get(b.partId)?.name ?? '', undefined, { numeric: true }),
  );

  // Part picker: narrowed by search (same matching as the parts list) and type.
  const typeIds = picker.typeId ? c.types.descendants(picker.typeId) : null;
  const candidates = searchParts(c, picker.search, c.parts.filter((p) => !typeIds || typeIds.has(p.partTypeId)));
  if (picker.partId && !candidates.some((p) => p.id === picker.partId)) picker.partId = 0n;

  const add = async (e: Event) => {
    e.preventDefault();
    const part = c.partById.get(picker.partId);
    if (!part) return;
    const ok = await act(
      (conn) => conn.reducers.addPartUsage({ partId: part.id, projectId, quantity: Math.max(1, picker.quantity), notes: picker.notes }),
      `Added "${part.name}"`,
    );
    if (ok) picker = { ...picker, partId: 0n, quantity: 1, notes: '' };
  };

  const toBuild = usages.reduce((n, u) => n + reserved(u), 0);
  // Cost estimate from the last price paid for each part (parts never bought with a price are left out).
  let cost = 0;
  let priced = 0;
  const currencies = new Set<string>();
  for (const u of usages) {
    const lp = lastPrice(c, u.partId);
    if (!lp) continue;
    cost += lp.price * u.quantity;
    priced++;
    currencies.add(lp.currency);
  }
  const built = usages.reduce((n, u) => n + u.consumed, 0);
  const build = () => {
    if (!confirm(`Mark this project as built? ${toBuild} reserved unit(s) will be taken out of stock. You can undo this per part.`)) return;
    act((conn) => conn.reducers.buildProject({ projectId }), `Used up ${toBuild} unit(s)`);
  };

  return html`
    <div class="toolbar">
      <h2>Parts used
        ${priced
          ? html`<span class="muted small" title="From the last price paid for each part${priced < usages.length ? `; ${usages.length - priced} part(s) have no price` : ''}">
              · about ${money(cost, currencies.size === 1 ? [...currencies][0] : '')}${priced < usages.length ? ` (${priced}/${usages.length} priced)` : ''}</span>`
          : nothing}
      </h2>
      <div class="actions">
      <button @click=${() => ((bom.open = !bom.open), rerender())}>${bom.open ? 'Close BOM' : 'Check / import BOM'}</button>
      ${toBuild
        ? html`<button title="Take every reserved part out of stock" @click=${build}>Mark built</button>`
        : built
          ? html`<span class="ok-text small">All parts built in</span>`
          : nothing}
      </div>
    </div>
    ${bom.open ? bomSection(c, projectId) : nothing}
    ${usages.length
      ? html`<table class="list">
          <thead><tr><th>Part</th><th class="hide-sm">Type</th><th class="num hide-sm">Owned</th><th class="num">Avail.</th><th class="num">Built</th><th class="num">Qty</th><th>Notes</th><th></th></tr></thead>
          <tbody>
            ${usages.map((u) => {
              const part = c.partById.get(u.partId);
              // Only units still reserved can be short; built ones are already done.
              const avail = part ? available(c, part) : 0;
              const short = avail < 0 && reserved(u) > 0;
              const coming = part ? onOrder(c, part) : 0;
              return usageRow(
                c,
                u,
                part?.name ?? `#${u.partId}`,
                href(`parts/${u.partId}`),
                part ? c.types.pathName(part.partTypeId) : '',
                html`<td class="num hide-sm">${part?.quantity ?? 0}</td>
                  <td class="num ${short ? 'warn' : ''}" title=${short ? `Over-allocated: need ${-avail} more` : ''}>
                    ${avail}
                    ${short && coming
                      ? html`<div class="small ${coming >= -avail ? 'ok-text' : 'muted'}" title="Ordered but not yet received">${coming} on order</div>`
                      : nothing}
                  </td>
                  ${builtCell(u)}`,
              );
            })}
          </tbody>
        </table>`
      : html`<p class="muted">No parts assigned yet.</p>`}
    ${c.parts.length
      ? html`<form class="card inline-form" @submit=${add}>
          <label class="grow">Find part
            <input type="search" placeholder="Name or part number" .value=${live(picker.search)}
              @input=${(e: Event) => ((picker.search = val(e)), rerender())} />
          </label>
          <label>Type
            <select @change=${(e: Event) => ((picker.typeId = toId(val(e))), rerender())}>${treeOptions(c.types, picker.typeId, { none: 'All types' })}</select>
          </label>
          <label class="grow">Part
            <select required @change=${(e: Event) => (picker.partId = toId(val(e)))}>
              <option value="" .selected=${picker.partId === 0n} disabled>${candidates.length ? `Choose (${candidates.length})…` : 'No matches'}</option>
              ${candidates.map(
                (p) => html`<option value=${String(p.id)} .selected=${p.id === picker.partId}>${p.name}${p.mpn ? ` (${p.mpn})` : ''} · ${available(c, p)} avail.</option>`,
              )}
            </select>
          </label>
          <label class="narrow">Qty <input type="number" min="1" .value=${live(String(picker.quantity))} @input=${(e: Event) => (picker.quantity = num(e))} /></label>
          <label class="grow">Notes <input .value=${live(picker.notes)} @input=${(e: Event) => (picker.notes = val(e))} /></label>
          <div class="actions"><button type="submit" class="primary">Add part</button></div>
        </form>`
      : html`<p class="muted small"><a href=${href('parts/new')}>Add some parts</a> first.</p>`}`;
}

// ---------------------------------------------------------------------------------------------
// BOM: paste lines ("3 ESP32-S3") or a KiCad / EasyEDA / JLCPCB BOM CSV, check it against stock,
// and set the project's parts from it.

const bom: { open: boolean; text: string; reqs: Requirement[] | null; prune: boolean; chosen: Map<number, bigint>; project: bigint } = {
  open: false,
  text: '',
  reqs: null,
  prune: false,
  chosen: new Map(),
  project: 0n,
};

interface BomRow {
  req: Requirement;
  part?: Part;
  by?: string;
  candidates: Part[];
  ambiguous?: boolean;
}

function bomSection(c: Catalog, projectId: bigint): TemplateResult {
  if (bom.project !== projectId) Object.assign(bom, { text: '', reqs: null, prune: false, chosen: new Map(), project: projectId });
  const rows: BomRow[] = (bom.reqs ?? []).map((req) => {
    const pickedId = bom.chosen.get(req.line);
    const picked = pickedId ? c.partById.get(pickedId) : undefined;
    if (picked) return { req, part: picked, by: 'chosen', candidates: [] };
    const m = matchRequirement(c, req);
    if (m.kind === 'found') return { req, part: m.part, by: m.by, candidates: [] };
    if (m.kind === 'ambiguous') return { req, candidates: m.candidates, ambiguous: true };
    // Nothing matched: suggest parts matching any word.
    const words = [req.reference, ...req.fallbacks].join(' ').split(/\s+/).filter((w) => w.length >= 2);
    const seen = new Set<Part>();
    for (const w of words) for (const p of searchParts(c, w).slice(0, 5)) seen.add(p);
    return { req, candidates: [...seen].slice(0, 10) };
  });

  // Needs per part (duplicate rows are summed), counting this project's reserved and built units.
  const need = new Map<bigint, { quantity: number; notes: string[] }>();
  for (const r of rows) {
    if (!r.part) continue;
    const n = need.get(r.part.id) ?? { quantity: 0, notes: [] };
    n.quantity += r.req.quantity;
    if (r.req.notes) n.notes.push(r.req.notes);
    need.set(r.part.id, n);
  }
  const usages = c.usagesByProject.get(projectId) ?? [];
  const usageOf = (partId: bigint) => usages.find((u) => u.partId === partId);
  const shortfall = (p: Part) => {
    const u = usageOf(p.id);
    const have = available(c, p) + (u ? reserved(u) : 0) + (u?.consumed ?? 0);
    return Math.max(0, (need.get(p.id)?.quantity ?? 0) - have);
  };
  const resolved = rows.filter((r) => r.part).length;
  const unresolved = rows.length - resolved;
  const short = [...need.keys()].filter((id) => shortfall(c.partById.get(id)!) > 0).length;
  const toRemove = bom.prune ? usages.filter((u) => !need.has(u.partId)) : [];

  const check = (e: Event) => {
    e.preventDefault();
    bom.reqs = parseRequirements(bom.text);
    bom.chosen.clear();
    rerender();
  };
  const load = async (e: Event) => {
    const file = (e.target as HTMLInputElement).files?.[0];
    if (!file) return;
    bom.text = await file.text();
    bom.reqs = parseRequirements(bom.text);
    bom.chosen.clear();
    rerender();
  };
  const apply = async () => {
    let n = 0;
    for (const [partId, { quantity, notes }] of need) {
      const u = usageOf(partId);
      const note = notes.join('; ');
      const ok = u
        ? u.quantity === quantity || (await act((conn) => conn.reducers.updatePartUsage({ id: u.id, quantity: Math.max(quantity, u.consumed, 1), notes: note || u.notes })))
        : await act((conn) => conn.reducers.addPartUsage({ partId, projectId, quantity, notes: note }));
      if (!ok) return;
      n++;
    }
    for (const u of toRemove) if (!(await act((conn) => conn.reducers.removePartUsage({ id: u.id })))) return;
    flashDone(`Project parts set from the BOM: ${n} part(s)${toRemove.length ? `, ${toRemove.length} removed` : ''}${unresolved ? `, ${unresolved} line(s) skipped` : ''}`);
  };

  return html`
    <form class="card" @submit=${check}>
      <label><span>Paste a BOM: lines like <code>3 ESP32-S3</code> or <code>10x 2N2222 -- note</code>, or a CSV exported from KiCad, EasyEDA or JLCPCB</span>
        <textarea class="bom-input" rows="6" placeholder=${'2 ESP32-S3-DevKitC-1\n4 10k 0805 -- pull-ups\n1 AMS1117-3.3'} .value=${live(bom.text)} @input=${(e: Event) => (bom.text = val(e))}></textarea>
      </label>
      <div class="actions" style="margin-top: 0.5rem">
        <button type="submit" class="primary">Check</button>
        <label class="check">or load a file <input type="file" accept=".csv,.txt,.tsv,text/csv,text/plain" @change=${load} /></label>
      </div>
    </form>
    ${bom.reqs
      ? html`<table class="list bom-results">
            <thead><tr><th>Status</th><th class="num">Need</th><th class="num">Avail.</th><th>Part</th><th class="hide-sm">Requested</th></tr></thead>
            <tbody>
              ${rows.map((r) => {
                const p = r.part;
                const sf = p ? shortfall(p) : 0;
                const status = !p ? (r.ambiguous ? 'ambiguous' : 'missing') : sf ? 'short' : 'ok';
                const coming = p ? onOrder(c, p) : 0;
                return html`<tr>
                  <td class="status-${status}">${status}${status === 'short' ? html` ${sf}${coming ? html`<div class="muted small">${coming} on order</div>` : nothing}` : nothing}</td>
                  <td class="num">${r.req.quantity}</td>
                  <td class="num">${p ? available(c, p) : ''}</td>
                  <td>
                    ${p
                      ? html`<a href=${href(`parts/${p.id}`)}>${p.name}</a>
                          ${r.by && !['id', 'exact', 'chosen'].includes(r.by) ? html`<span class="muted small">[${r.by} match]</span>` : nothing}`
                      : nothing}
                    ${!p || r.by === 'chosen' || (r.by && !['id', 'exact'].includes(r.by))
                      ? html`<select class="small" @change=${(e: Event) => (bom.chosen.set(r.req.line, toId(val(e))), rerender())}>
                          <option value="0" .selected=${!bom.chosen.get(r.req.line)}>${p ? 'Change…' : r.candidates.length ? 'Choose a part…' : 'Choose from all parts…'}</option>
                          ${(r.candidates.length ? r.candidates : c.parts).map(
                            (x) => html`<option value=${String(x.id)} .selected=${bom.chosen.get(r.req.line) === x.id}>${x.name}${x.value ? ` · ${x.value}` : ''}${x.package ? ` · ${x.package}` : ''} (${available(c, x)} avail.)</option>`,
                          )}
                        </select>
                        ${!p ? html` <a class="small" href=${href('parts/new')} target="_blank">+ new part</a>` : nothing}`
                      : nothing}
                  </td>
                  <td class="hide-sm small">${r.req.reference}${r.req.notes ? html`<div class="muted">${r.req.notes}</div>` : nothing}</td>
                </tr>`;
              })}
            </tbody>
          </table>
          <div class="card inline-form">
            <span>${resolved} of ${rows.length} line(s) matched${short ? html`, <span class="warn">${short} short</span>` : nothing}${unresolved ? html`, <span class="warn">${unresolved} unresolved (skipped)</span>` : nothing}.</span>
            <label class="check"><input type="checkbox" .checked=${bom.prune} @change=${(e: Event) => ((bom.prune = (e.target as HTMLInputElement).checked), rerender())} />
              Remove parts not in the BOM${toRemove.length ? ` (${toRemove.length})` : ''}</label>
            <button class="primary" ?disabled=${!resolved} @click=${apply} title="Set each matched part's quantity in this project to the BOM's (safe to repeat)">Set project parts from BOM</button>
          </div>`
      : nothing}`;
}

function flashDone(text: string): void {
  bom.reqs = null;
  bom.open = false;
  flash(true, text);
}
