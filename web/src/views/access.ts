// Settings › Access: this browser's identity and role; admins add and remove editors.

import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';
import { Identity } from 'spacetimedb';

import { access, act, app, errorText, flash, rerender } from '../app';
import { byName } from '../state';
import { val } from '../ui';

let draft = { identity: '', name: '', admin: false, claimName: '' };

function parseIdentity(s: string): Identity | null {
  const hex = s.trim().replace(/^0x/i, '');
  return /^[0-9a-f]{64}$/i.test(hex) ? Identity.fromString(hex) : null;
}

export function accessSection(): TemplateResult | typeof nothing {
  const conn = app.conn;
  const me = conn?.identity;
  if (!conn || !me || !app.ready) return nothing;
  const role = access();
  const unclaimed = [...conn.db.myAccess.iter()][0]?.unclaimed ?? false;
  // Only admins receive this list; it is empty for everyone else.
  const editors = [...conn.db.editorList.iter()].sort((a, b) => Number(b.admin) - Number(a.admin) || byName(a, b));
  const d = draft;

  const add = async (e: Event) => {
    e.preventDefault();
    const identity = parseIdentity(d.identity);
    if (!identity) return void act(() => Promise.reject(new Error('An identity is 64 hex digits (shown under Settings on that device)')));
    if (await act((c) => c.reducers.setEditor({ identity, name: d.name.trim(), admin: d.admin }), 'Editor saved')) {
      draft = { ...d, identity: '', name: '', admin: false };
      rerender();
    }
  };

  return html`
    <h2>Access</h2>
    <p class="small">
      This browser: <strong>${role}</strong><br />
      Identity: <code class="wrap">${me.toHexString()}</code>
      <button type="button" class="tiny" @click=${() => navigator.clipboard?.writeText(me.toHexString())}>Copy</button>
    </p>
    <p class="muted small">
      Anyone can read the catalog. Only editors can change it, and only admins can see the editor list and add or remove editors.
      To give another device (or the <code>parts</code> CLI) write access, send its identity to an admin.
      The identity belongs to the token above: clearing it or this browser's storage gives you a new, read-only identity.
    </p>
    ${unclaimed
      ? html`<form class="card row" @submit=${(e: Event) => (e.preventDefault(), conn.reducers.claimAdmin({ name: d.claimName.trim() }).then(() => flash(true, 'You are now the admin'), (err) => flash(false, errorText(err))))}>
          <span class="grow">This catalog has no editors yet. The first to claim it becomes its admin.</span>
          <input placeholder="Name for this device" .value=${live(d.claimName)} @input=${(e: Event) => (d.claimName = val(e))} />
          <button type="submit" class="primary">Claim admin</button>
        </form>`
      : role !== 'admin'
        ? nothing
        : html`<table class="list">
          <thead><tr><th>Name</th><th>Identity</th><th>Role</th>${role === 'admin' ? html`<th></th>` : nothing}</tr></thead>
          <tbody>
            ${editors.map((e) => {
              const mine = e.identity.isEqual(me);
              return html`<tr>
                <td>${e.name || html`<span class="muted">(unnamed)</span>`}${mine ? html` <span class="muted">(you)</span>` : nothing}</td>
                <td><code class="small" title=${e.identity.toHexString()}>${e.identity.toHexString().slice(0, 16)}…</code></td>
                <td>${e.admin ? 'admin' : 'editor'}</td>
                ${role === 'admin'
                  ? html`<td class="nowrap">
                      <button type="button" class="tiny" @click=${() => act((c) => c.reducers.setEditor({ identity: e.identity, name: e.name, admin: !e.admin }), e.admin ? 'No longer admin' : 'Now an admin')}>${e.admin ? 'Make editor' : 'Make admin'}</button>
                      <button type="button" class="tiny" @click=${() => confirm(`Remove write access for ${e.name || 'this identity'}?`) && act((c) => c.reducers.removeEditor({ identity: e.identity }), 'Editor removed')}>Remove</button>
                    </td>`
                  : nothing}
              </tr>`;
            })}
          </tbody>
        </table>`}
    ${role === 'admin'
      ? html`<form class="card grid-form" @submit=${add}>
          <label class="span2">Identity to add
            <input required placeholder="64 hex digits" .value=${live(d.identity)} @input=${(e: Event) => (d.identity = val(e))} />
          </label>
          <label>Name <input placeholder="e.g. Workshop PC" .value=${live(d.name)} @input=${(e: Event) => (d.name = val(e))} /></label>
          <label class="row"><input type="checkbox" .checked=${live(d.admin)} @change=${(e: Event) => (d.admin = (e.target as HTMLInputElement).checked)} /> Admin (can manage editors)</label>
          <div class="actions span2"><button type="submit" class="primary">Add editor</button></div>
        </form>`
      : nothing}`;
}
