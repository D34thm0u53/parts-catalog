import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { href, replaceParams, toId } from '../app';
import { available, type Catalog } from '../state';
import { listOptions, val } from '../ui';

export function projectsView(c: Catalog, params: URLSearchParams): TemplateResult {
  const q = params.get('q') ?? '';
  const statusId = toId(params.get('status'));
  const set = (patch: { q?: string; status?: bigint }) => replaceParams({ q, status: statusId, ...patch });
  const needle = q.trim().toLowerCase();
  const rows = c.projects.filter(
    (p) => (!statusId || p.projectStatusId === statusId) && (!needle || p.name.toLowerCase().includes(needle)),
  );

  return html`
    <section>
      <div class="toolbar">
        <h1>Projects</h1>
        <a class="button primary" href=${href('projects/new', { status: statusId })}>+ New project</a>
      </div>
      <div class="filters">
        <input type="search" placeholder="Search projects…" .value=${live(q)} @input=${(e: Event) => set({ q: val(e) })} />
        <select title="Status" @change=${(e: Event) => set({ status: toId(val(e)) })}>
          ${listOptions(c.statuses, statusId, 'All statuses')}
        </select>
        ${needle || statusId ? html`<a class="button" href=${href('projects')}>Clear</a>` : nothing}
      </div>
      ${rows.length
        ? html`<table class="list">
            <thead><tr><th>Name</th><th>Status</th><th class="num">Parts</th><th class="hide-sm">Updated</th></tr></thead>
            <tbody>
              ${rows.map((p) => {
                const usages = c.usagesByProject.get(p.id) ?? [];
                const units = usages.reduce((n, u) => n + u.quantity, 0);
                const short = usages.filter((u) => {
                  const part = c.partById.get(u.partId);
                  return part && available(c, part) < 0;
                }).length;
                return html`<tr>
                  <td><a href=${href(`projects/${p.id}`)}>${p.name}</a></td>
                  <td>${c.statusById.get(p.projectStatusId)?.name ?? html`<span class="muted">—</span>`}</td>
                  <td class="num">
                    ${usages.length} <span class="muted small">(${units} units)</span>
                    ${short ? html`<div class="warn small">${short} over-allocated</div>` : nothing}
                  </td>
                  <td class="hide-sm small">${p.updatedAt.toDate().toLocaleDateString()}</td>
                </tr>`;
              })}
            </tbody>
          </table>`
        : html`<p class="empty">${c.projects.length ? 'No projects match these filters.' : 'No projects yet.'}</p>`}
    </section>`;
}
