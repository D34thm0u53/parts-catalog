import { html, nothing, type TemplateResult } from 'lit-html';

import { act, app, flash, href, navigate, rerender, toId } from '../app';
import type { Part, PurchaseOrder } from '../module_bindings/types';
import { available, isLow, lastLine, lastPrice, money, onOrder, qtyUnit, toBuy, today, type Catalog } from '../state';
import { listOptions, val } from '../ui';

/** Parts left out of "create order" (unticked). Cleared when the page is opened again. */
const skipped = new Set<bigint>();
let supplierId = 0n;
let seq = -1;

/**
 * What to buy: parts that projects have reserved more of than owned + on order, and parts below
 * their minimum stock. Optionally turns the list into a new order with one supplier.
 */
export function shortagesView(c: Catalog): TemplateResult {
  if (seq !== app.navSeq) {
    seq = app.navSeq;
    skipped.clear();
    supplierId = c.suppliers.length === 1 ? c.suppliers[0].id : 0n;
  }
  const rows = c.parts
    .map((p) => ({ p, buy: toBuy(c, p), forProjects: available(c, p) + onOrder(c, p) < 0, last: lastLine(c, p.id) }))
    .filter((r) => r.buy > 0)
    .sort((a, b) => Number(b.forProjects) - Number(a.forProjects) || a.p.name.localeCompare(b.p.name, undefined, { numeric: true }));
  const chosen = rows.filter((r) => !skipped.has(r.p.id));

  const createOrder = async () => {
    const sup = c.supplierById.get(supplierId);
    if (!sup || !chosen.length) return;
    const currency = c.orders.find((o) => o.supplierId === sup.id && o.currency)?.currency ?? c.orders.find((o) => o.currency)?.currency ?? '';
    const before = new Set([...(app.conn?.db.purchaseOrder.iter() ?? [])].map((o) => o.id));
    const ok = await act((conn) =>
      conn.reducers.createPurchaseOrder({ supplierId: sup.id, orderRef: '', orderedOn: today(), expectedOn: '', notes: 'From the shopping list', currency }),
    );
    if (!ok) return;
    const order = [...(app.conn?.db.purchaseOrder.iter() ?? [])]
      .filter((o) => !before.has(o.id) && o.supplierId === sup.id)
      .reduce<PurchaseOrder | undefined>((best, o) => (!best || o.id > best.id ? o : best), undefined);
    if (!order) return flash(false, 'The order was created but could not be found; see Orders');
    for (const { p, buy } of chosen) {
      // Reuse the SKU and price from the last order with this supplier.
      const prev = lastLine(c, p.id, sup.id)?.line;
      const added = await act((conn) =>
        conn.reducers.addOrderLine({ purchaseOrderId: order.id, partId: p.id, quantity: buy, supplierSku: prev?.supplierSku ?? '', notes: '', unitPrice: prev?.unitPrice ?? 0 }),
      );
      if (!added) return navigate(href(`orders/${order.id}`));
    }
    flash(true, `Order created with ${chosen.length} line(s). Mark it received when it arrives.`);
    navigate(href(`orders/${order.id}`));
  };

  const why = (r: { p: Part; forProjects: boolean }) =>
    r.forProjects ? html`<span class="warn">projects</span>` : html`<span class="muted">below min ${r.p.minQuantity}</span>`;

  return html`
    <section>
      <div class="toolbar"><h1>Shopping list</h1></div>
      <p class="muted small">
        Parts that projects have reserved more of than you own (after counting what's on order), and parts below their minimum
        stock (set a minimum on the part's page). <strong>To buy</strong> brings each back to zero shortage, or up to its minimum.
      </p>
      ${rows.length
        ? html`<table class="list">
              <thead><tr><th></th><th>Part</th><th class="num">To buy</th><th class="num">Avail.</th><th class="num hide-sm">On order</th><th>Why</th><th class="hide-sm">Last bought</th></tr></thead>
              <tbody>
                ${rows.map((r) => {
                  const lp = lastPrice(c, r.p.id);
                  return html`<tr>
                    <td><input type="checkbox" .checked=${!skipped.has(r.p.id)} title="Include in a new order"
                      @change=${(e: Event) => ((e.target as HTMLInputElement).checked ? skipped.delete(r.p.id) : skipped.add(r.p.id), rerender())} /></td>
                    <td>
                      <a href=${href(`parts/${r.p.id}`)}>${r.p.name}</a>
                      ${r.p.mpn ? html`<div class="muted small">${r.p.mpn}</div>` : nothing}
                    </td>
                    <td class="num"><strong>${qtyUnit(r.buy, r.p.unit)}</strong></td>
                    <td class="num ${available(c, r.p) < 0 ? 'warn' : ''}">${available(c, r.p)}</td>
                    <td class="num hide-sm">${onOrder(c, r.p) || html`<span class="muted">—</span>`}</td>
                    <td class="small">${why(r)}${isLow(c, r.p) && r.forProjects ? html`<div class="muted">and below min</div>` : nothing}</td>
                    <td class="small hide-sm">
                      ${r.last
                        ? html`${c.supplierById.get(r.last.order.supplierId)?.name ?? '?'}${r.last.line.supplierSku ? html` · ${r.last.line.supplierSku}` : nothing}${lp ? html` · ${money(lp.price, lp.currency)}` : nothing}`
                        : html`<span class="muted">never ordered</span>`}
                    </td>
                  </tr>`;
                })}
              </tbody>
            </table>
            ${c.suppliers.length
              ? html`<div class="card inline-form">
                  <label class="grow">Create an order for the ${chosen.length} ticked part(s) with
                    <select @change=${(e: Event) => ((supplierId = toId(val(e))), rerender())}>${listOptions(c.suppliers, supplierId, 'Choose a supplier…')}</select>
                  </label>
                  <div class="actions"><button class="primary" ?disabled=${!supplierId || !chosen.length} @click=${createOrder}>Create order</button></div>
                </div>`
              : html`<p class="muted small"><a href=${href('suppliers')}>Add a supplier</a> to turn this list into an order.</p>`}`
        : html`<p class="empty">Nothing to buy: every reservation is covered and nothing is below its minimum.</p>`}
    </section>`;
}
