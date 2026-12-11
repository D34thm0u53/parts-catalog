import { DbConnection } from './module_bindings';

export interface Settings {
  host: string;
  database: string;
  /** Auth token for this device's identity. Filled in automatically on first connect. */
  token: string;
}

export type Status = 'disconnected' | 'connecting' | 'connected' | 'error';

const SETTINGS_KEY = 'parts_catalog.settings';

export const DEFAULT_SETTINGS: Settings = {
  host: import.meta.env.VITE_STDB_HOST || 'wss://maincloud.spacetimedb.com',
  database: import.meta.env.VITE_STDB_DB || 'parts-catalog',
  token: '',
};

export function loadSettings(): Settings {
  try {
    return { ...DEFAULT_SETTINGS, ...JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? '{}') };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

export function saveSettings(settings: Settings): void {
  localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
}

export interface ConnectionCallbacks {
  onStatus(status: Status, message?: string): void;
  /** Initial subscription applied: every table is now in the client cache. */
  onReady(): void;
  /** Any subscribed row was inserted, updated or deleted. */
  onChange(): void;
}

const TABLES = ['part_type', 'location', 'manufacturer', 'project_status', 'part', 'project', 'part_usage', 'supplier', 'purchase_order', 'order_line', 'stock_movement', 'my_access', 'editor_list'];

/**
 * Opens a connection and subscribes to every table (the catalog is small, so the client keeps
 * all of it and filters locally). The token issued on first connect is saved so this device
 * keeps the same identity.
 */
export function connect(settings: Settings, cb: ConnectionCallbacks): DbConnection {
  cb.onStatus('connecting');

  const conn = DbConnection.builder()
    .withUri(settings.host)
    .withDatabaseName(settings.database)
    .withToken(settings.token || undefined)
    .onConnect((connection, _identity, token) => {
      if (token && token !== settings.token) {
        settings.token = token;
        saveSettings(settings);
      }
      cb.onStatus('connected');
      connection
        .subscriptionBuilder()
        .onApplied(() => cb.onReady())
        .onError((ctx) => cb.onStatus('error', `Subscription failed: ${String((ctx as { event?: unknown }).event ?? 'unknown error')}`))
        .subscribe(TABLES.map((t) => `SELECT * FROM ${t}`));
    })
    .onConnectError((_ctx, error) => cb.onStatus('error', `Connection failed: ${error.message}`))
    .onDisconnect((_ctx, error) => cb.onStatus('disconnected', error ? error.message : undefined))
    .build();

  const changed = () => cb.onChange();
  for (const table of [
    conn.db.partType,
    conn.db.location,
    conn.db.manufacturer,
    conn.db.projectStatus,
    conn.db.part,
    conn.db.project,
    conn.db.partUsage,
    conn.db.supplier,
    conn.db.purchaseOrder,
    conn.db.orderLine,
    conn.db.myAccess,
    conn.db.editorList,
  ]) {
    table.onInsert(changed);
    table.onDelete(changed);
    table.onUpdate(changed);
  }
  // Append-only: rows are only inserted (and deleted with their part).
  conn.db.stockMovement.onInsert(changed);
  conn.db.stockMovement.onDelete(changed);

  return conn;
}
