import { html, nothing, render, type TemplateResult } from 'lit-html';

import { app, canEdit, currentRoute, href, rerender, setRenderer } from './app';
import { connect, saveSettings, type Settings } from './connection';
import { snapshot } from './state';
import { locationsView, manufacturersView, statusesView, suppliersView, typesView } from './views/lookups';
import { orderDetailView } from './views/order-detail';
import { ordersView } from './views/orders';
import { partDetailView } from './views/part-detail';
import { partsView } from './views/parts';
import { projectDetailView } from './views/project-detail';
import { projectsView } from './views/projects';
import { settingsView } from './views/settings';
import { shortagesView } from './views/shortages';
import './style.css';

// ---------------------------------------------------------------------------------------------
// Connection (with automatic reconnect, e.g. after a phone wakes up)

let generation = 0;
let retryTimer: number | undefined;

function startConnection(): void {
  clearTimeout(retryTimer);
  const gen = ++generation;
  const old = app.conn;
  app.conn = null;
  app.ready = false;
  try {
    old?.disconnect();
  } catch {
    /* already closed */
  }
  app.conn = connect(app.settings, {
    onStatus(status, message) {
      if (gen !== generation) return;
      app.status = status;
      app.statusMessage = message ?? '';
      if (status === 'disconnected' || status === 'error') {
        app.ready = false;
        retryTimer = window.setTimeout(() => gen === generation && startConnection(), 5000);
      }
      rerender();
    },
    onReady() {
      if (gen !== generation) return;
      app.ready = true;
      rerender();
    },
    onChange() {
      if (gen === generation) rerender();
    },
  });
}

function reconnect(settings: Settings): void {
  app.settings = settings;
  saveSettings(settings);
  startConnection();
}

document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible' && (app.status === 'disconnected' || app.status === 'error')) startConnection();
});

// ---------------------------------------------------------------------------------------------
// Rendering

const NAV: [string, string][] = [
  ['parts', 'Parts'],
  ['projects', 'Projects'],
  ['orders', 'Orders'],
  ['shopping', 'Shopping'],
  ['types', 'Types'],
  ['locations', 'Locations'],
  ['manufacturers', 'Manufacturers'],
  ['suppliers', 'Suppliers'],
  ['statuses', 'Statuses'],
  ['settings', 'Settings'],
];

function body(): TemplateResult {
  const { path, params } = currentRoute();
  const [section = 'parts', id] = path;
  if (section === 'settings') return settingsView(reconnect);
  if (!app.ready || !app.conn) {
    return html`<p class="empty">
      ${app.status === 'error' ? html`<span class="warn">${app.statusMessage}</span><br />Retrying… check <a href=${href('settings')}>Settings</a>.` : 'Connecting…'}
    </p>`;
  }
  const c = snapshot(app.conn);
  switch (section) {
    case 'parts':
      return id ? partDetailView(c, id, params) : partsView(c, params);
    case 'projects':
      return id ? projectDetailView(c, id, params) : projectsView(c, params);
    case 'orders':
      return id ? orderDetailView(c, id, params) : ordersView(c, params);
    case 'shopping':
      return shortagesView(c);
    case 'suppliers':
      return suppliersView(c);
    case 'types':
      return typesView(c);
    case 'locations':
      return locationsView(c);
    case 'manufacturers':
      return manufacturersView(c);
    case 'statuses':
      return statusesView(c);
    default:
      return html`<p class="empty">Page not found. <a href=${href('parts')}>Go to parts</a></p>`;
  }
}

function shell(): TemplateResult {
  const section = currentRoute().path[0] ?? 'parts';
  return html`
    <header>
      <a class="brand" href=${href('parts')}>Parts Catalog</a>
      <nav>${NAV.map(([key, label]) => html`<a href=${href(key)} class=${section === key ? 'active' : ''}>${label}</a>`)}</nav>
      <span class="conn conn-${app.status}" title=${`${app.status}${app.statusMessage ? `: ${app.statusMessage}` : ''}`}></span>
    </header>
    ${app.flash
      ? html`<div class="flash ${app.flash.ok ? 'ok' : 'err'}" role="status">
          <span>${app.flash.text}</span>
          <button class="tiny" title="Dismiss" @click=${() => ((app.flash = null), rerender())}>×</button>
        </div>`
      : nothing}
    ${app.ready && !canEdit() && section !== 'settings'
      ? html`<div class="readonly-banner">Read-only: you can browse, but changes need write access. <a href=${href('settings')}>How to get it</a></div>`
      : nothing}
    <main>${body()}</main>`;
}

const root = document.getElementById('app')!;
setRenderer(() => render(shell(), root));

window.addEventListener('hashchange', () => {
  app.navSeq++;
  app.flash = app.flash?.ok ? app.flash : null;
  rerender();
});

if (!location.hash) history.replaceState(null, '', href('parts'));
startConnection();
rerender();
