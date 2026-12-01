import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, app, confirmDeleteAndRun, rerender } from '../app';
import type { DbConnection } from '../module_bindings';
import { num, safeLink, val } from '../ui';
import { focusOnce } from './tree-editor';

export type Values = Record<string, string | number>;

export interface Field {
  key: string;
  label: string;
  type?: 'text' | 'number' | 'url';
}

export interface LookupEditorConfig<T extends { id: bigint; name: string }> {
  key: string;
  title: string;
  noun: string;
  hint: string;
  rows: T[];
  /** Editable fields; the first must be `name`. */
  fields: Field[];
  /** Number of rows referencing this one, and a link to them. */
  usage(row: T): { count: number; href: string };
  create(conn: DbConnection, v: Values): Promise<unknown>;
  update(conn: DbConnection, id: bigint, v: Values): Promise<unknown>;
  remove(conn: DbConnection, id: bigint): Promise<unknown>;
}

interface FormState {
  seq: number;
  editId: bigint;
  values: Values;
}

const forms = new Map<string, FormState | null>();

export function lookupEditor<T extends { id: bigint; name: string }>(cfg: LookupEditorConfig<T>): TemplateResult {
  let form = forms.get(cfg.key) ?? null;
  if (form && form.seq !== app.navSeq) form = null;
  const open = (editId: bigint, values: Values | null) => {
    forms.set(cfg.key, values && { seq: app.navSeq, editId, values });
    if (values) app.flash = null; // opening a form clears old messages; closing after a save keeps "Saved"
    rerender();
  };
  const blank = (): Values =>
    Object.fromEntries(cfg.fields.map((f) => [f.key, f.type === 'number' ? (f.key === 'sortOrder' ? cfg.rows.length : 0) : '']));
  const fromRow = (row: T): Values =>
    Object.fromEntries(cfg.fields.map((f) => [f.key, (row as unknown as Values)[f.key] ?? '']));

  const save = async (e: Event) => {
    e.preventDefault();
    if (!form) return;
    const { editId, values } = form;
    const name = String(values.name).trim();
    const ok = editId
      ? await act((c) => cfg.update(c, editId, values), `Saved ${cfg.noun} "${name}"`)
      : await act((c) => cfg.create(c, values), `Added ${cfg.noun} "${name}"`);
    if (ok) open(0n, null);
  };

  const formTpl = (f: FormState) => html`
    <form class="card inline-form" @submit=${save}>
      ${cfg.fields.map(
        (field, i) => html`
          <label class=${field.type === 'number' ? 'narrow' : 'grow'}>${field.label}
            <input
              type=${field.type ?? 'text'}
              ?required=${field.key === 'name'}
              .value=${live(String(f.values[field.key]))}
              @input=${(e: Event) => (f.values[field.key] = field.type === 'number' ? num(e) : val(e))}
              ${i === 0 ? focusOnce : nothing}
            />
          </label>`,
      )}
      <div class="actions">
        <button type="submit" class="primary">${f.editId ? 'Save' : `Add ${cfg.noun}`}</button>
        <button type="button" @click=${() => open(0n, null)}>Cancel</button>
      </div>
    </form>`;

  const extra = cfg.fields.slice(1);
  return html`
    <section>
      <div class="toolbar">
        <h1>${cfg.title}</h1>
        <button class="primary" @click=${() => open(0n, blank())}>+ New ${cfg.noun}</button>
      </div>
      <p class="muted">${cfg.hint}</p>
      ${form && !form.editId ? formTpl(form) : nothing}
      ${cfg.rows.length
        ? html`<table class="list">
            <thead><tr><th>Name</th>${extra.map((f) => html`<th class="hide-sm">${f.label}</th>`)}<th>Used by</th><th></th></tr></thead>
            <tbody>
              ${cfg.rows.map((row) => {
                const u = cfg.usage(row);
                const values = fromRow(row);
                return html`
                  <tr>
                    <td>${row.name}</td>
                    ${extra.map((f) => html`<td class="hide-sm">${f.type === 'url' ? safeLink(String(values[f.key])) : values[f.key]}</td>`)}
                    <td><a href=${u.href}>${u.count}</a></td>
                    <td class="row-actions">
                      <button class="small" @click=${() => open(row.id, values)}>Edit</button>
                      <button class="small danger" @click=${() => confirmDeleteAndRun(`${cfg.noun} "${row.name}"`, (c) => cfg.remove(c, row.id))}>Delete</button>
                    </td>
                  </tr>
                  ${form && form.editId === row.id ? html`<tr><td colspan=${extra.length + 3}>${formTpl(form)}</td></tr>` : nothing}`;
              })}
            </tbody>
          </table>`
        : html`<p class="empty">No ${cfg.noun}s yet.</p>`}
    </section>`;
}
