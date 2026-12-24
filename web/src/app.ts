// Shared app state, routing and actions used by every view.

import type { DbConnection } from './module_bindings';
import { loadSettings, type Settings, type Status } from './connection';

export const app = {
  conn: null as DbConnection | null,
  settings: loadSettings() as Settings,
  status: 'disconnected' as Status,
  statusMessage: '',
  ready: false,
  flash: null as { ok: boolean; text: string } | null,
  /** Bumped on every hash navigation; views use it to reset their form drafts. */
  navSeq: 0,
};

let renderer: () => void = () => {};
let scheduled = false;

export function setRenderer(fn: () => void): void {
  renderer = fn;
}

/** Re-renders on the next animation frame (coalesces bursts of row updates). */
export function rerender(): void {
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    renderer();
  });
}

// ---------------------------------------------------------------------------------------------
// Routing: #/segment/segment?key=value

export interface Route {
  path: string[];
  params: URLSearchParams;
}

export function currentRoute(): Route {
  const raw = location.hash.replace(/^#\/?/, '');
  const [path, query] = raw.split('?', 2);
  return { path: path.split('/').filter(Boolean).map(decodeURIComponent), params: new URLSearchParams(query ?? '') };
}

export function href(path: string, params?: Record<string, string | bigint | number | null | undefined>): string {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(params ?? {})) {
    if (v !== null && v !== undefined && v !== '' && v !== 0n) q.set(k, String(v));
  }
  const qs = q.toString();
  return `#/${path}${qs ? `?${qs}` : ''}`;
}

export function navigate(hash: string): void {
  location.hash = hash;
}

/** Updates query params without adding a history entry or resetting drafts (e.g. typing in search). */
export function replaceParams(params: Record<string, string | bigint | null | undefined>): void {
  const { path } = currentRoute();
  history.replaceState(null, '', href(path.join('/'), params));
  rerender();
}

/** Parses an id from a query param or select value; 0n if absent or invalid. */
export function toId(value: string | null | undefined): bigint {
  if (!value || !/^\d+$/.test(value)) return 0n;
  return BigInt(value);
}

// ---------------------------------------------------------------------------------------------
// Actions

let flashTimer: number | undefined;

export function flash(ok: boolean, text: string): void {
  app.flash = { ok, text };
  clearTimeout(flashTimer);
  if (ok) flashTimer = window.setTimeout(() => ((app.flash = null), rerender()), 3000);
  rerender();
}

export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/**
 * This browser's access level: 'admin' and 'editor' can write; 'read-only' can only look.
 * The server currently reports at least 'editor' for everyone (write access is open).
 */
export function access(): 'admin' | 'editor' | 'read-only' {
  if (!app.conn || !app.ready) return 'read-only';
  const role = [...app.conn.db.myAccess.iter()][0]?.role;
  return role === 'admin' || role === 'editor' ? role : 'read-only';
}

export const canEdit = (): boolean => access() !== 'read-only';

/**
 * Runs a reducer call. Shows `okText` on success or the server's error message on failure.
 * Returns whether it succeeded.
 */
export async function act(fn: (conn: DbConnection) => Promise<unknown>, okText?: string): Promise<boolean> {
  const conn = app.conn;
  if (!conn || app.status !== 'connected') {
    flash(false, 'Not connected');
    return false;
  }
  if (!canEdit()) {
    flash(false, 'Read-only: this browser is not an editor. See Settings › Access.');
    return false;
  }
  try {
    await fn(conn);
    if (okText) flash(true, okText);
    else rerender();
    return true;
  } catch (e) {
    flash(false, errorText(e));
    return false;
  }
}

/** Asks for confirmation, then runs a delete reducer. */
export async function confirmDeleteAndRun(what: string, fn: (conn: DbConnection) => Promise<unknown>): Promise<boolean> {
  if (!confirm(`Delete ${what}? This cannot be undone.`)) return false;
  return act(fn, `Deleted ${what}`);
}
