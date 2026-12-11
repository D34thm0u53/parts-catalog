import { html, nothing, type TemplateResult } from 'lit-html';
import { live } from 'lit-html/directives/live.js';

import { act, app, confirmDeleteAndRun, href, navigate, rerender, toId } from '../app';
import { focusOnce } from '../components/tree-editor';
import type { OrderLine, PurchaseOrder } from '../module_bindings/types';
import { searchParts } from '../search';
import { available, lastLine, money, onOrder, orderStatus, orderTotal, today, type Catalog } from '../state';
import { listOptions, num, treeOptions, val } from '../ui';
import { orderLabel, statusBadge } from './orders';

interface OrderDraft {
  supplierId: bigint;
  orderRef: string;
  orderedOn: string;
  expectedOn: string;
  cancelled: boolean;
  notes: string;
  currency: string;
}

let state: { key: string; seq: number; d: OrderDraft } | null = null;
let picker = { search: '', typeId: 0n, partId: 0n, quantity: 1, supplierSku: '', notes: '', unitPrice: 0 };
/** Per-line "receive N" inputs, defaulting to everything outstanding. */
const receiveQty = new Map<bigint, number>();

const fromOrder = (o: PurchaseOrder): OrderDraft => ({
  supplierId: o.supplierId,
  orderRef: o.orderRef,
  orderedOn: o.orderedOn,
  expectedOn: o.expectedOn,
  cancelled: o.cancelled,
  notes: o.notes,
  currency: o.currency,
});

export function orderDetailView(c: Catalog, idParam: string, params: URLSearchParams): TemplateResult {
  const isNew = idParam === 'new';
  const order = isNew ? undefined : c.orderById.get(toId(idParam));
  if (!isNew && !order) return html`<p class="empty">Order not found. <a href=${href('orders')}>Back to orders</a></p>`;

  if (!state || state.key !== idParam || state.seq !== app.navSeq) {
    state = {
      key: idParam,
      seq: app.navSeq,
      d: order
        ? fromOrder(order)
        : {
            supplierId: toId(params.get('supplier')) || (c.suppliers.length === 1 ? c.suppliers[0].id : 0n),
            orderRef: '',
            orderedOn: today(),
            expectedOn: '',
            cancelled: false,
            notes: '',
            // Default to the currency last used with any order.
            currency: c.orders.find((o) => o.currency)?.currency ?? '',
          },
    };
    picker = { search: '', typeId: 0n, partId: toId(params.get('part')), quantity: Math.max(1, Number(params.get('qty')) || 1), supplierSku: '', notes: '', unitPrice: 0 };
    receiveQty.clear();
  }
  const d = state.d;

  const save = async (e: Event) => {
    e.preventDefault();
    if (order) {
      await act((conn) => conn.reducers.updatePurchaseOrder({ id: order.id, ...d }), 'Saved');
      return;
    }
    const { cancelled: _, ...args } = d;
    const ok = await act((conn) => conn.reducers.createPurchaseOrder(args), 'Order created');
    if (!ok) return;
    // Open the new order so lines can be added: the highest id with these fields is ours.
    const created = [...(app.conn?.db.purchaseOrder.iter() ?? [])]
      .filter((o) => o.supplierId === d.supplierId && o.orderRef === d.orderRef.trim() && o.orderedOn === d.orderedOn.trim())
      .reduce<PurchaseOrder | undefined>((best, o) => (!best || o.id > best.id ? o : best), undefined);
    navigate(created ? href(`orders/${created.id}`, { part: picker.partId }) : href('orders'));
  };

  if (!c.suppliers.length && !order) {
    return html`<section>
      <h1>New order</h1>
      <p class="empty">An order needs a supplier. <a href=${href('suppliers')}>Add a supplier</a> first.</p>
    </section>`;
  }

  return html`
    <section>
      <div class="toolbar">
        <h1>${order ? orderLabel(c, order) : 'New order'} ${order ? statusBadge(c, order) : nothing}</h1>
        ${order
          ? html`<button class="danger" @click=${async () => {
              if (await confirmDeleteAndRun(`order "${orderLabel(c, order)}" (received units stay in stock)`, (conn) => conn.reducers.deletePurchaseOrder({ id: order.id })))
                navigate(href('orders'));
            }}>Delete</button>`
          : nothing}
      </div>
      <form class="card grid-form" @submit=${save}>
        <label>Supplier
          <select required @change=${(e: Event) => (d.supplierId = toId(val(e)))}>
            ${d.supplierId ? nothing : html`<option value="" selected disabled>Choose a supplier…</option>`}
            ${listOptions(c.suppliers, d.supplierId)}
          </select>
        </label>
        <label>Order number / reference
          <input maxlength="200" .value=${live(d.orderRef)} @input=${(e: Event) => (d.orderRef = val(e))} ${isNew ? focusOnce : nothing} />
        </label>
        <label>Ordered on
          <input type="date" required .value=${live(d.orderedOn)} @input=${(e: Event) => (d.orderedOn = val(e))} />
        </label>
        <label>Expected
          <input type="date" .value=${live(d.expectedOn)} @input=${(e: Event) => (d.expectedOn = val(e))} />
        </label>
        <label><span>Currency <span class="small">· of the line prices, e.g. AUD</span></span>
          <input maxlength="10" .value=${live(d.currency)} @input=${(e: Event) => (d.currency = val(e))} />
        </label>
        <label class="span2">Notes
          <textarea rows="2" .value=${live(d.notes)} @input=${(e: Event) => (d.notes = val(e))}></textarea>
        </label>
        <div class="actions span2">
          <button type="submit" class="primary">${order ? 'Save' : 'Create order'}</button>
          ${order
            ? html`<label class="check"><input type="checkbox" .checked=${live(d.cancelled)} @change=${(e: Event) => (d.cancelled = (e.target as HTMLInputElement).checked)} /> Cancelled</label>`
            : nothing}
          <a class="button" href=${href('orders')}>${order ? 'Back' : 'Cancel'}</a>
        </div>
      </form>
      ${order ? linesSection(c, order) : nothing}
    </section>`;
}

function linesSection(c: Catalog, order: PurchaseOrder): TemplateResult {
  const lines = [...(c.linesByOrder.get(order.id) ?? [])].sort((a, b) =>
    (c.partById.get(a.partId)?.name ?? '').localeCompare(c.partById.get(b.partId)?.name ?? '', undefined, { numeric: true }),
  );
  const status = orderStatus(c, order);
  const canReceive = !order.cancelled && status !== 'received';

  const typeIds = picker.typeId ? c.types.descendants(picker.typeId) : null;
  const hits = new Set(searchParts(c, picker.search, c.parts.filter((p) => !typeIds || typeIds.has(p.partTypeId))));
  const candidates = c.parts.filter((p) => p.id === picker.partId || hits.has(p));
  const total = orderTotal(c, order);
  // Prefill SKU / price from the last time this part was bought from this supplier.
  const choose = (partId: bigint) => {
    picker.partId = partId;
    const prev = lastLine(c, partId, order.supplierId)?.line;
    if (prev && !picker.supplierSku) picker.supplierSku = prev.supplierSku;
    if (prev && !picker.unitPrice) picker.unitPrice = prev.unitPrice;
    rerender();
  };

  const add = async (e: Event) => {
    e.preventDefault();
    const part = c.partById.get(picker.partId);
    if (!part) return;
    const ok = await act(
      (conn) =>
        conn.reducers.addOrderLine({
          purchaseOrderId: order.id,
          partId: part.id,
          quantity: Math.max(1, picker.quantity),
          supplierSku: picker.supplierSku,
          notes: picker.notes,
          unitPrice: Math.max(0, picker.unitPrice || 0),
        }),
      `Added "${part.name}"`,
    );
    if (ok) picker = { ...picker, partId: 0n, quantity: 1, supplierSku: '', notes: '', unitPrice: 0 };
  };

  return html`
    <div class="toolbar section-head">
      <h2>Lines ${total !== undefined ? html`<span class="muted small">· total ${money(total, order.currency)}</span>` : nothing}</h2>
      ${canReceive && lines.length
        ? html`<button class="primary" @click=${() => act((conn) => conn.reducers.receiveOrder({ id: order.id }), 'Everything received and added to stock')}>Receive all</button>`
        : nothing}
    </div>
    ${lines.length
      ? html`<table class="list">
          <thead><tr><th>Part</th><th class="hide-sm">Supplier SKU</th><th class="num">Ordered</th><th class="num hide-sm">Unit price</th><th class="num">Received</th><th>Receive</th><th></th></tr></thead>
          <tbody>${lines.map((l) => lineRow(c, l, canReceive))}</tbody>
        </table>`
      : html`<p class="muted">No lines yet.</p>`}
    ${order.cancelled
      ? nothing
      : html`<form class="card inline-form" @submit=${add}>
          <label class="grow">Find part
            <input type="search" placeholder="Name, part number, value…" .value=${live(picker.search)}
              @input=${(e: Event) => ((picker.search = val(e)), rerender())} />
          </label>
          <label>Type
            <select @change=${(e: Event) => ((picker.typeId = toId(val(e))), rerender())}>${treeOptions(c.types, picker.typeId, { none: 'All types' })}</select>
          </label>
          <label class="grow">Part
            <select required @change=${(e: Event) => choose(toId(val(e)))}>
              <option value="" .selected=${picker.partId === 0n} disabled>${candidates.length ? `Choose (${candidates.length})…` : 'No matches'}</option>
              ${candidates.map(
                (p) => html`<option value=${String(p.id)} .selected=${p.id === picker.partId}>${p.name}${p.mpn ? ` (${p.mpn})` : ''} · ${available(c, p)} avail.</option>`,
              )}
            </select>
          </label>
          <label class="narrow">Qty <input type="number" min="1" .value=${live(String(picker.quantity))} @input=${(e: Event) => (picker.quantity = num(e))} /></label>
          <label>Supplier SKU <input .value=${live(picker.supplierSku)} @input=${(e: Event) => (picker.supplierSku = val(e))} /></label>
          <label class="narrow">Unit price <input type="number" min="0" step="any" .value=${live(picker.unitPrice ? String(picker.unitPrice) : '')}
            @input=${(e: Event) => (picker.unitPrice = Number(val(e)) || 0)} /></label>
          <label class="grow">Notes <input .value=${live(picker.notes)} @input=${(e: Event) => (picker.notes = val(e))} /></label>
          <div class="actions">
            <button type="submit" class="primary">Add line</button>
            <a class="button" href=${href('parts/new', { order: order.id })} title="Create a part that isn't in the catalog yet (quantity 0), then add it here">+ New part</a>
          </div>
        </form>`}`;
}

function lineRow(c: Catalog, l: OrderLine, canReceive: boolean): TemplateResult {
  const part = c.partById.get(l.partId);
  const remaining = Math.max(0, l.quantity - l.received);
  const want = Math.min(remaining, Math.max(1, receiveQty.get(l.id) ?? remaining));
  const update = (quantity: number, supplierSku: string, unitPrice = l.unitPrice) =>
    act((conn) => conn.reducers.updateOrderLine({ id: l.id, quantity, supplierSku, notes: l.notes, unitPrice }), 'Saved');
  const unreceive = () => {
    const answer = prompt(`Un-receive how many of ${part?.name ?? 'this part'}? This removes them from stock again (max ${l.received}).`, String(l.received));
    const n = Number(answer);
    if (!answer || !Number.isInteger(n) || n < 1) return;
    act((conn) => conn.reducers.unreceiveOrderLine({ id: l.id, quantity: n }), `Removed ${n} from stock`);
  };

  return html`<tr>
    <td>
      <a href=${href(`parts/${l.partId}`)}>${part?.name ?? `#${l.partId}`}</a>
      ${part?.mpn ? html`<div class="muted small">${part.mpn}</div>` : nothing}
      ${l.notes ? html`<div class="muted small">${l.notes}</div>` : nothing}
    </td>
    <td class="hide-sm">
      <input class="notes-input" .value=${live(l.supplierSku)} placeholder="—"
        @change=${(e: Event) => val(e) !== l.supplierSku && update(l.quantity, val(e))} />
    </td>
    <td class="num">
      <input class="qty-input" type="number" min=${Math.max(1, l.received)} .value=${live(String(l.quantity))}
        @change=${(e: Event) => {
          const q = num(e);
          if (q >= Math.max(1, l.received) && q !== l.quantity) update(q, l.supplierSku);
          else rerender();
        }} />
    </td>
    <td class="num hide-sm">
      <input class="qty-input price-input" type="number" min="0" step="any" placeholder="—" .value=${live(l.unitPrice ? String(l.unitPrice) : '')}
        @change=${(e: Event) => {
          const price = Math.max(0, Number(val(e)) || 0);
          if (price !== l.unitPrice) update(l.quantity, l.supplierSku, price);
        }} />
    </td>
    <td class="num ${remaining === 0 ? 'ok-text' : ''}">${l.received}</td>
    <td class="nowrap">
      ${canReceive && remaining > 0
        ? html`<input class="qty-input" type="number" min="1" max=${remaining} .value=${live(String(want))}
              @input=${(e: Event) => receiveQty.set(l.id, num(e))} />
            <button class="small" @click=${async () => {
              const n = Math.min(remaining, Math.max(1, receiveQty.get(l.id) ?? remaining));
              if (await act((conn) => conn.reducers.receiveOrderLine({ id: l.id, quantity: n }), `Received ${n} × ${part?.name ?? 'part'}`))
                receiveQty.delete(l.id);
            }}>Receive</button>`
        : remaining === 0
          ? html`<span class="muted small">all arrived</span>`
          : html`<span class="muted small">${remaining} not received</span>`}
    </td>
    <td class="row-actions">
      ${l.received > 0 ? html`<button class="small" title="Undo a receipt" @click=${unreceive}>Un-receive</button>` : nothing}
      ${l.received === 0
        ? html`<button class="small danger" @click=${() => act((conn) => conn.reducers.removeOrderLine({ id: l.id }), 'Line removed')}>Remove</button>`
        : nothing}
    </td>
  </tr>`;
}

/** "On order" section for the part page: open lines for this part, plus adding it to an open order. */
let addToOrder = { orderId: 0n, quantity: 1 };
let addToOrderKey = '';

export function partOrdersSection(c: Catalog, partId: bigint): TemplateResult {
  const key = `${partId}:${app.navSeq}`;
  if (addToOrderKey !== key) {
    addToOrderKey = key;
    addToOrder = { orderId: 0n, quantity: 1 };
  }
  const part = c.partById.get(partId);
  const lines = (c.linesByPart.get(partId) ?? [])
    .map((l) => ({ l, o: c.orderById.get(l.purchaseOrderId) }))
    .filter((x): x is { l: OrderLine; o: PurchaseOrder } => !!x.o)
    .sort((a, b) => b.o.orderedOn.localeCompare(a.o.orderedOn));
  const open = c.orders.filter((o) => {
    const s = orderStatus(c, o);
    return s === 'open' || s === 'partial';
  });
  const waiting = part ? onOrder(c, part) : 0;

  const add = async (e: Event) => {
    e.preventDefault();
    const o = c.orderById.get(addToOrder.orderId);
    if (!o) return;
    const ok = await act(
      (conn) => conn.reducers.addOrderLine({
          purchaseOrderId: o.id,
          partId,
          quantity: Math.max(1, addToOrder.quantity),
          supplierSku: lastLine(c, partId, o.supplierId)?.line.supplierSku ?? '',
          notes: '',
          unitPrice: lastLine(c, partId, o.supplierId)?.line.unitPrice ?? 0,
        }),
      `Added to order ${orderLabel(c, o)}`,
    );
    if (ok) addToOrder = { orderId: 0n, quantity: 1 };
  };

  return html`
    <h2>Orders ${waiting ? html`<span class="badge">${waiting} on order</span>` : nothing}</h2>
    ${lines.length
      ? html`<table class="list">
          <thead><tr><th>Order</th><th>Status</th><th class="hide-sm">Expected</th><th class="num">Ordered</th><th class="num">Received</th></tr></thead>
          <tbody>
            ${lines.map(
              ({ l, o }) => html`<tr>
                <td><a href=${href(`orders/${o.id}`)}>${orderLabel(c, o)}</a> <span class="muted small">${o.orderedOn}</span></td>
                <td>${statusBadge(c, o)}</td>
                <td class="small hide-sm">${o.expectedOn || html`<span class="muted">—</span>`}</td>
                <td class="num">${l.quantity}</td>
                <td class="num">${l.received}</td>
              </tr>`,
            )}
          </tbody>
        </table>`
      : html`<p class="muted">Never ordered.</p>`}
    ${open.length
      ? html`<form class="card inline-form" @submit=${add}>
          <label class="grow">Add to open order
            <select required @change=${(e: Event) => (addToOrder.orderId = toId(val(e)))}>
              <option value="" .selected=${addToOrder.orderId === 0n} disabled>Choose an order…</option>
              ${open.map((o) => html`<option value=${String(o.id)} .selected=${o.id === addToOrder.orderId}>${orderLabel(c, o)} (${o.orderedOn})</option>`)}
            </select>
          </label>
          <label class="narrow">Qty <input type="number" min="1" .value=${live(String(addToOrder.quantity))} @input=${(e: Event) => (addToOrder.quantity = num(e))} /></label>
          <div class="actions">
            <button type="submit" class="primary">Add</button>
            <a class="button" href=${href('orders/new', { part: partId })}>+ New order</a>
          </div>
        </form>`
      : html`<p class="muted small"><a href=${href('orders/new', { part: partId })}>Create an order</a> to track units you've bought that haven't arrived yet.</p>`}`;
}
