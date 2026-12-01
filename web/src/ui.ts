import { html, nothing, type TemplateResult } from 'lit-html';
import type { Tree } from './state';

/** Value of the element that fired an input/change event. */
export const val = (e: Event): string => (e.target as HTMLInputElement).value;

export const num = (e: Event): number => {
  const n = Number(val(e));
  return Number.isFinite(n) ? Math.trunc(n) : 0;
};

const INDENT = '   ';

/**
 * `<option>`s for a tree table, indented by depth. Values are ids, so selections never depend
 * on names. `none` adds a leading option with value 0; `exclude` hides a subtree (used when
 * choosing a new parent so a node can't be moved under itself).
 */
export function treeOptions(
  tree: Tree<{ id: bigint; parentId: bigint; name: string; sortOrder: number }>,
  selected: bigint,
  opts: { none?: string; exclude?: bigint } = {},
): TemplateResult {
  return html`${opts.none !== undefined ? html`<option value="0" .selected=${selected === 0n}>${opts.none}</option>` : nothing}
  ${tree.flatten(opts.exclude).map(
    ({ node, depth }) => html`<option value=${String(node.id)} .selected=${node.id === selected}>${INDENT.repeat(depth)}${node.name}</option>`,
  )}`;
}

/** `<option>`s for a flat lookup list. */
export function listOptions(rows: { id: bigint; name: string }[], selected: bigint, none?: string): TemplateResult {
  return html`${none !== undefined ? html`<option value="0" .selected=${selected === 0n}>${none}</option>` : nothing}
  ${rows.map((r) => html`<option value=${String(r.id)} .selected=${r.id === selected}>${r.name}</option>`)}`;
}

/** Renders a URL as a link only if it looks like http(s), so stored text can't inject a javascript: link. */
export function safeLink(url: string, label?: string): TemplateResult | typeof nothing {
  if (!url) return nothing;
  return /^https?:\/\//i.test(url) ? html`<a href=${url} target="_blank" rel="noopener noreferrer">${label ?? url}</a>` : html`${url}`;
}

