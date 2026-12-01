import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';
import { ref } from 'lit-html/directives/ref.js';

import { act, app, confirmDeleteAndRun, rerender, toId } from '../app';
import type { DbConnection } from '../module_bindings';
import type { Tree } from '../state';
import { num, treeOptions, val } from '../ui';

interface Row {
  id: bigint;
  parentId: bigint;
  name: string;
  description: string;
  sortOrder: number;
}

export interface TreeDraft {
  name: string;
  parentId: bigint;
  description: string;
  sortOrder: number;
}

export interface TreeEditorConfig<T extends Row> {
  /** Unique key for this editor's form state. */
  key: string;
  title: string;
  /** Singular noun, e.g. "type". */
  noun: string;
  /** Hint shown under the title. */
  hint: string;
  tree: Tree<T>;
  /** Parts directly assigned to a node. */
  directParts(id: bigint): number;
  /** Link to the parts list filtered to a node (and its descendants). */
  partsHref(id: bigint): string;
  create(conn: DbConnection, d: TreeDraft): Promise<unknown>;
  update(conn: DbConnection, id: bigint, d: TreeDraft): Promise<unknown>;
  remove(conn: DbConnection, id: bigint): Promise<unknown>;
}

/** Open form: editing a node (`editId`) or adding a node (`editId` 0, parent in the draft). */
interface FormState {
  seq: number;
  editId: bigint;
  draft: TreeDraft;
}

const forms = new Map<string, FormState | null>();
const focused = new WeakSet<Element>();

/**
 * Focuses an element the first time it is rendered. Deferred because lit calls refs before a
 * new template's DOM is attached to the document.
 */
export const focusOnce = ref((el) => {
  if (el instanceof HTMLElement && !focused.has(el)) {
    focused.add(el);
    setTimeout(() => el.focus());
  }
});

export function treeEditor<T extends Row>(cfg: TreeEditorConfig<T>): TemplateResult {
  let form = forms.get(cfg.key) ?? null;
  if (form && form.seq !== app.navSeq) form = null;
  const open = (f: Omit<FormState, 'seq'> | null) => {
    forms.set(cfg.key, f && { ...f, seq: app.navSeq });
    if (f) app.flash = null; // opening a form clears old messages; closing after a save keeps "Saved"
    rerender();
  };

  // Totals including descendants.
  const totals = new Map<bigint, number>();
  const total = (id: bigint): number => {
    let n = totals.get(id);
    if (n !== undefined) return n;
    n = cfg.directParts(id);
    for (const child of cfg.tree.children.get(id) ?? []) n += total(child.id);
    totals.set(id, n);
    return n;
  };

  const save = async (e: Event) => {
    e.preventDefault();
    if (!form) return;
    const { editId, draft } = form;
    const ok = editId
      ? await act((c) => cfg.update(c, editId, draft), `Saved ${cfg.noun} "${draft.name.trim()}"`)
      : await act((c) => cfg.create(c, draft), `Added ${cfg.noun} "${draft.name.trim()}"`);
    if (ok) open(null);
  };

  const formTpl = (f: FormState) => html`
    <form class="card inline-form" @submit=${save}>
      <label>Name
        <input required maxlength="200" .value=${live(f.draft.name)} @input=${(e: Event) => (f.draft.name = val(e))} ${focusOnce} />
      </label>
      <label>Parent
        <select @change=${(e: Event) => (f.draft.parentId = toId(val(e)))}>
          ${treeOptions(cfg.tree, f.draft.parentId, { none: '(top level)', exclude: f.editId || undefined })}
        </select>
      </label>
      <label class="grow">Description
        <input .value=${live(f.draft.description)} @input=${(e: Event) => (f.draft.description = val(e))} />
      </label>
      <label class="narrow">Order
        <input type="number" .value=${live(String(f.draft.sortOrder))} @input=${(e: Event) => (f.draft.sortOrder = num(e))} />
      </label>
      <div class="actions">
        <button type="submit" class="primary">${f.editId ? 'Save' : `Add ${cfg.noun}`}</button>
        <button type="button" @click=${() => open(null)}>Cancel</button>
      </div>
    </form>`;

  const newAt = (parentId: bigint) =>
    open({ editId: 0n, draft: { name: '', parentId, description: '', sortOrder: (cfg.tree.children.get(parentId)?.length ?? 0) } });

  const rows = cfg.tree.flatten().map(({ node, depth }) => {
    const n = total(node.id);
    const editing = form && form.editId === node.id;
    const addingHere = form && !form.editId && form.draft.parentId === node.id;
    return html`
      <li class="tree-row" style=${`--depth:${depth}`}>
        <div class="tree-line">
          <a class="tree-name" href=${cfg.partsHref(node.id)} title="Show parts">${node.name}</a>
          <span class="badge" title="Parts in this ${cfg.noun} and below">${n}</span>
          ${node.description ? html`<span class="muted small">${node.description}</span>` : nothing}
          <span class="row-actions">
            <button class="small" title="Add sub-${cfg.noun}" @click=${() => newAt(node.id)}>+ sub</button>
            <button class="small" @click=${() =>
              open({ editId: node.id, draft: { name: node.name, parentId: node.parentId, description: node.description, sortOrder: node.sortOrder } })}>Edit</button>
            <button class="small danger" @click=${() =>
              confirmDeleteAndRun(`${cfg.noun} "${node.name}"`, (c) => cfg.remove(c, node.id))}>Delete</button>
          </span>
        </div>
        ${editing || addingHere ? formTpl(form!) : nothing}
      </li>`;
  });

  return html`
    <section>
      <div class="toolbar">
        <h1>${cfg.title}</h1>
        <button class="primary" @click=${() => newAt(0n)}>+ New ${cfg.noun}</button>
      </div>
      <p class="muted">${cfg.hint}</p>
      ${form && !form.editId && form.draft.parentId === 0n ? formTpl(form) : nothing}
      ${rows.length ? html`<ul class="tree">${rows}</ul>` : html`<p class="empty">No ${cfg.noun}s yet.</p>`}
    </section>`;
}
