import { html, nothing, type TemplateResult } from 'lit-html';

import { href, replaceParams, toId } from '../app';
import type { PurchaseOrder } from '../module_bindings/types';
import { isOverdue, ORDER_STATUS_LABEL, orderStatus, outstanding, type Catalog, type OrderStatus } from '../state';
import { listOptions, val } from '../ui';

const FILTERS: [string, string][] = [
  ['open', 'Open (not fully received)'],
  ['received', 'Received'],
  ['cancelled', 'Cancelled'],
  ['all', 'All orders'],
];

/** "Mouser · 123-456" (or "#id" when there is no reference). */
export function orderLabel(c: Catalog, o: PurchaseOrder): string {
  return `${c.supplierById.get(o.supplierId)?.name ?? '?'} · ${o.orderRef || `#${o.id}`}`;
}

export function statusBadge(c: Catalog, o: PurchaseOrder): TemplateResult {
  const s = orderStatus(c, o);
  const overdue = isOverdue(c, o);
  return html`<span class="badge status-${s} ${overdue ? 'overdue' : ''}">${ORDER_STATUS_LABEL[s]}${overdue ? ' · overdue' : ''}</span>`;
}

const matches = (filter: string, s: OrderStatus) =>
  filter === 'all' || (filter === 'open' ? s === 'open' || s === 'partial' : s === filter);

/** Supplier orders. Filters live in the URL (`status`, `supplier`). Default: open orders. */
export function ordersView(c: Catalog, params: URLSearchParams): TemplateResult {
  const status = params.get('status') ?? 'open';
  const supplierId = toId(params.get('supplier'));
  const set = (patch: { status?: string; supplier?: bigint }) => replaceParams({ status, supplier: supplierId, ...patch });
  const rows = c.orders.filter((o) => (!supplierId || o.supplierId === supplierId) && matches(status, orderStatus(c, o)));
  const units = rows.reduce((n, o) => n + outstanding(c, o), 0);

  return html`
    <section>
      <div class="toolbar">
        <h1>Orders</h1>
        <a class="button primary" href=${href('orders/new', { supplier: supplierId })}>+ New order</a>
      </div>
      <p class="muted">Parts ordered from suppliers. Units still to arrive show as “on order”; receiving them adds them to the quantity owned.</p>
      <div class="filters">
        <select title="Status" @change=${(e: Event) => set({ status: val(e) })}>
          ${FILTERS.map(([v, label]) => html`<option value=${v} .selected=${v === status}>${label}</option>`)}
        </select>
        <select title="Supplier" @change=${(e: Event) => set({ supplier: toId(val(e)) })}>
          ${listOptions(c.suppliers, supplierId, 'All suppliers')}
        </select>
      </div>
      <p class="muted small">${rows.length} order${rows.length === 1 ? '' : 's'} · ${units} unit${units === 1 ? '' : 's'} to arrive</p>
      ${rows.length
        ? html`<table class="list">
            <thead>
              <tr><th>Order</th><th>Status</th><th class="hide-sm">Ordered</th><th>Expected</th><th class="num hide-sm">Lines</th><th class="num">To arrive</th></tr>
            </thead>
            <tbody>
              ${rows.map((o) => {
                const lines = c.linesByOrder.get(o.id) ?? [];
                const out = outstanding(c, o);
                return html`<tr>
                  <td><a href=${href(`orders/${o.id}`)}>${orderLabel(c, o)}</a></td>
                  <td>${statusBadge(c, o)}</td>
                  <td class="small hide-sm nowrap">${o.orderedOn}</td>
                  <td class="small nowrap ${isOverdue(c, o) ? 'warn' : ''}">${o.expectedOn || html`<span class="muted">—</span>`}</td>
                  <td class="num hide-sm">${lines.length}</td>
                  <td class="num">${out || html`<span class="muted">—</span>`}</td>
                </tr>`;
              })}
            </tbody>
          </table>`
        : html`<p class="empty">
            ${c.orders.length ? 'No orders match these filters.' : nothing}
            ${!c.orders.length && !c.suppliers.length
              ? html`No orders yet. <a href=${href('suppliers')}>Add a supplier</a> first.`
              : !c.orders.length
                ? 'No orders yet. Add one with “+ New order”.'
                : nothing}
          </p>`}
    </section>`;
}
