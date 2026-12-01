import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, app, confirmDeleteAndRun, href, navigate, rerender, toId } from '../app';
import { focusOnce } from '../components/tree-editor';
import { available, type Catalog } from '../state';
import { listOptions, num, safeLink, treeOptions, val } from '../ui';
import { usageRow } from './part-detail';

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

  // Part picker: narrowed by text and (id-based) type filter.
  const needle = picker.search.trim().toLowerCase();
  const typeIds = picker.typeId ? c.types.descendants(picker.typeId) : null;
  const candidates = c.parts.filter(
    (p) =>
      (!typeIds || typeIds.has(p.partTypeId)) &&
      (!needle || p.name.toLowerCase().includes(needle) || p.mpn.toLowerCase().includes(needle)),
  );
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

  return html`
    <h2>Parts used</h2>
    ${usages.length
      ? html`<table class="list">
          <thead><tr><th>Part</th><th class="hide-sm">Type</th><th class="num hide-sm">Owned</th><th class="num">Avail.</th><th class="num">Qty</th><th>Notes</th><th></th></tr></thead>
          <tbody>
            ${usages.map((u) => {
              const part = c.partById.get(u.partId);
              const avail = part ? available(c, part) : 0;
              return usageRow(
                c,
                u,
                part?.name ?? `#${u.partId}`,
                href(`parts/${u.partId}`),
                part ? c.types.pathName(part.partTypeId) : '',
                html`<td class="num hide-sm">${part?.quantity ?? 0}</td>
                  <td class="num ${avail < 0 ? 'warn' : ''}" title=${avail < 0 ? `Over-allocated: need ${-avail} more` : ''}>${avail}</td>`,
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
