import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { app, rerender } from '../app';
import { DEFAULT_SETTINGS, type Settings } from '../connection';
import { val } from '../ui';

let draft: { seq: number; s: Settings; showToken: boolean } | null = null;

export function settingsView(reconnect: (s: Settings) => void): TemplateResult {
  if (!draft || draft.seq !== app.navSeq) draft = { seq: app.navSeq, s: { ...app.settings }, showToken: false };
  const d = draft;
  const identity = app.conn?.identity?.toHexString();

  return html`
    <section>
      <h1>Settings</h1>
      <p class="muted">Connection settings are stored in this browser only.</p>
      <form class="card grid-form" @submit=${(e: Event) => (e.preventDefault(), reconnect({ ...d.s }))}>
        <label class="span2">Server
          <input required .value=${live(d.s.host)} @input=${(e: Event) => (d.s.host = val(e).trim())} />
          <span class="muted small">e.g. wss://maincloud.spacetimedb.com or ws://localhost:3000</span>
        </label>
        <label class="span2">Database
          <input required .value=${live(d.s.database)} @input=${(e: Event) => (d.s.database = val(e).trim())} />
        </label>
        <label class="span2">Token
          <span class="row">
            <input class="grow" type=${d.showToken ? 'text' : 'password'} autocomplete="off" .value=${live(d.s.token)}
              @input=${(e: Event) => (d.s.token = val(e).trim())} placeholder="(created automatically)" />
            <button type="button" @click=${() => ((d.showToken = !d.showToken), rerender())}>${d.showToken ? 'Hide' : 'Show'}</button>
          </span>
          <span class="muted small">Identifies this device. Leave blank to get a new anonymous identity.</span>
        </label>
        <div class="actions span2">
          <button type="submit" class="primary">Save &amp; reconnect</button>
          <button type="button" @click=${() => ((d.s = { ...DEFAULT_SETTINGS, token: d.s.token }), rerender())}>Reset server/database to defaults</button>
        </div>
      </form>
      <p class="small">
        Status: <strong>${app.status}</strong>${app.statusMessage ? html` · <span class="muted">${app.statusMessage}</span>` : nothing}<br />
        ${identity ? html`Identity: <code class="wrap">${identity}</code>` : nothing}
      </p>
      <p class="muted small">
        Note: this database has no access control. Anyone who knows the server and database name can read and edit the catalog.
      </p>
    </section>`;
}

