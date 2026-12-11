import type { DbConnection } from './module_bindings';
import type {
  Location,
  Manufacturer,
  OrderLine,
  Part,
  PartType,
  PartUsage,
  Project,
  ProjectStatus,
  PurchaseOrder,
  StockMovement,
  Supplier,
} from './module_bindings/types';

interface TreeRow {
  id: bigint;
  parentId: bigint;
  name: string;
  sortOrder: number;
}

const byOrderThenName = (a: { sortOrder: number; name: string }, b: { sortOrder: number; name: string }) =>
  a.sortOrder - b.sortOrder || a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' });

export const byName = (a: { name: string }, b: { name: string }) =>
  a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' });

/** Index over a parent_id tree table (part types, locations). Id 0 is the virtual root. */
export class Tree<T extends TreeRow> {
  readonly byId = new Map<bigint, T>();
  readonly children = new Map<bigint, T[]>();

  constructor(rows: Iterable<T>) {
    for (const row of rows) this.byId.set(row.id, row);
    for (const row of this.byId.values()) {
      // A row whose parent is missing is shown at the top level rather than lost.
      const parent = this.byId.has(row.parentId) ? row.parentId : 0n;
      let list = this.children.get(parent);
      if (!list) this.children.set(parent, (list = []));
      list.push(row);
    }
    for (const list of this.children.values()) list.sort(byOrderThenName);
  }

  get size(): number {
    return this.byId.size;
  }

  /** Nodes from the top level down to `id` (empty if `id` doesn't exist). */
  path(id: bigint): T[] {
    const out: T[] = [];
    const seen = new Set<bigint>();
    let node = this.byId.get(id);
    while (node && !seen.has(node.id)) {
      seen.add(node.id);
      out.unshift(node);
      node = this.byId.get(node.parentId);
    }
    return out;
  }

  pathName(id: bigint, sep = ' › '): string {
    return this.path(id).map((n) => n.name).join(sep);
  }

  /** `id` and every id below it. */
  descendants(id: bigint): Set<bigint> {
    const out = new Set<bigint>();
    const stack = [id];
    while (stack.length) {
      const next = stack.pop()!;
      if (out.has(next)) continue;
      out.add(next);
      for (const child of this.children.get(next) ?? []) stack.push(child.id);
    }
    return out;
  }

  /** Depth-first list for indented display. Skips the subtree rooted at `exclude`, if given. */
  flatten(exclude?: bigint): { node: T; depth: number }[] {
    const out: { node: T; depth: number }[] = [];
    const walk = (parent: bigint, depth: number) => {
      for (const node of this.children.get(parent) ?? []) {
        if (node.id === exclude) continue;
        out.push({ node, depth });
        walk(node.id, depth + 1);
      }
    };
    walk(0n, 0);
    return out;
  }
}

/** Everything the views need, derived from the client cache once per render. */
export interface Catalog {
  types: Tree<PartType>;
  locations: Tree<Location>;
  manufacturers: Manufacturer[];
  manufacturerById: Map<bigint, Manufacturer>;
  statuses: ProjectStatus[];
  statusById: Map<bigint, ProjectStatus>;
  parts: Part[];
  partById: Map<bigint, Part>;
  projects: Project[];
  projectById: Map<bigint, Project>;
  usagesByPart: Map<bigint, PartUsage[]>;
  usagesByProject: Map<bigint, PartUsage[]>;
  /** Units of each part reserved by projects (assigned, not yet used up by a build). */
  usedByPart: Map<bigint, number>;
  suppliers: Supplier[];
  supplierById: Map<bigint, Supplier>;
  /** Newest first. */
  orders: PurchaseOrder[];
  orderById: Map<bigint, PurchaseOrder>;
  linesByOrder: Map<bigint, OrderLine[]>;
  linesByPart: Map<bigint, OrderLine[]>;
  /** Units of each part ordered but not yet received (cancelled orders excluded). */
  onOrderByPart: Map<bigint, number>;
  /** Stock history per part, newest first. */
  movementsByPart: Map<bigint, StockMovement[]>;
}

function group<K, V>(rows: V[], key: (v: V) => K): Map<K, V[]> {
  const out = new Map<K, V[]>();
  for (const row of rows) {
    const k = key(row);
    let list = out.get(k);
    if (!list) out.set(k, (list = []));
    list.push(row);
  }
  return out;
}

export function snapshot(conn: DbConnection): Catalog {
  const manufacturers = [...conn.db.manufacturer.iter()].sort(byName);
  const statuses = [...conn.db.projectStatus.iter()].sort(byOrderThenName);
  const parts = [...conn.db.part.iter()].sort(byName);
  const projects = [...conn.db.project.iter()].sort(byName);
  const usages = [...conn.db.partUsage.iter()];
  const usedByPart = new Map<bigint, number>();
  for (const u of usages) usedByPart.set(u.partId, (usedByPart.get(u.partId) ?? 0) + reserved(u));
  const suppliers = [...conn.db.supplier.iter()].sort(byName);
  const orders = [...conn.db.purchaseOrder.iter()].sort((a, b) => b.orderedOn.localeCompare(a.orderedOn) || Number(b.id - a.id));
  const orderById = new Map(orders.map((o) => [o.id, o]));
  const lines = [...conn.db.orderLine.iter()];
  const onOrderByPart = new Map<bigint, number>();
  for (const l of lines) {
    if (l.received >= l.quantity || orderById.get(l.purchaseOrderId)?.cancelled !== false) continue;
    onOrderByPart.set(l.partId, (onOrderByPart.get(l.partId) ?? 0) + l.quantity - l.received);
  }
  return {
    types: new Tree(conn.db.partType.iter()),
    locations: new Tree(conn.db.location.iter()),
    manufacturers,
    manufacturerById: new Map(manufacturers.map((m) => [m.id, m])),
    statuses,
    statusById: new Map(statuses.map((s) => [s.id, s])),
    parts,
    partById: new Map(parts.map((p) => [p.id, p])),
    projects,
    projectById: new Map(projects.map((p) => [p.id, p])),
    usagesByPart: group(usages, (u) => u.partId),
    usagesByProject: group(usages, (u) => u.projectId),
    usedByPart,
    suppliers,
    supplierById: new Map(suppliers.map((s) => [s.id, s])),
    orders,
    orderById,
    linesByOrder: group(lines, (l) => l.purchaseOrderId),
    linesByPart: group(lines, (l) => l.partId),
    onOrderByPart,
    movementsByPart: group(
      [...conn.db.stockMovement.iter()].sort((a, b) => Number(b.id - a.id)),
      (m) => m.partId,
    ),
  };
}

/** Below its minimum stock: available + on order < min (only when a minimum is set). */
export function isLow(c: Catalog, p: Part): boolean {
  return p.minQuantity > 0 && available(c, p) + onOrder(c, p) < p.minQuantity;
}

/**
 * Units to buy to cover what projects have reserved and get back to the minimum:
 * max(0, min − (available + on order)).
 */
export function toBuy(c: Catalog, p: Part): number {
  return Math.max(0, p.minQuantity - (available(c, p) + onOrder(c, p)));
}

/** The most recent order line for a part (cancelled orders skipped), with its order. */
export function lastLine(c: Catalog, partId: bigint, supplierId?: bigint): { line: OrderLine; order: PurchaseOrder } | undefined {
  for (const order of c.orders) {
    if (order.cancelled || (supplierId !== undefined && order.supplierId !== supplierId)) continue;
    const line = (c.linesByOrder.get(order.id) ?? []).find((l) => l.partId === partId);
    if (line) return { line, order };
  }
  return undefined;
}

/** The most recent price paid for a part, with that order's currency. */
export function lastPrice(c: Catalog, partId: bigint): { price: number; currency: string } | undefined {
  for (const order of c.orders) {
    if (order.cancelled) continue;
    const line = (c.linesByOrder.get(order.id) ?? []).find((l) => l.partId === partId && l.unitPrice > 0);
    if (line) return { price: line.unitPrice, currency: order.currency };
  }
  return undefined;
}

/** Sum of quantity × price over an order's lines, or undefined if no line has a price. */
export function orderTotal(c: Catalog, order: PurchaseOrder): number | undefined {
  const lines = c.linesByOrder.get(order.id) ?? [];
  return lines.some((l) => l.unitPrice > 0) ? lines.reduce((n, l) => n + l.quantity * l.unitPrice, 0) : undefined;
}

/** "0.12", "0.0034" (sub-cent prices keep their digits), plus the currency if known. */
export function money(amount: number, currency = ''): string {
  const s = Math.abs(amount * 100 - Math.round(amount * 100)) > 1e-9 ? String(Number(amount.toFixed(4))) : amount.toFixed(2);
  return currency ? `${s} ${currency}` : s;
}

/** "5" for pieces, "5 m" when the part has a unit. */
export function qtyUnit(n: number, unit: string): string {
  return unit ? `${n} ${unit}` : String(n);
}

/** Owned minus assigned to projects (negative = over-allocated). */
export function available(c: Catalog, part: Part): number {
  return part.quantity - (c.usedByPart.get(part.id) ?? 0);
}

/** Units of a usage still reserved: assigned to the project but not yet used up by building it. */
export function reserved(u: { quantity: number; consumed: number }): number {
  return Math.max(0, u.quantity - u.consumed);
}

/** Units of a part ordered but not yet received. */
export function onOrder(c: Catalog, part: Part): number {
  return c.onOrderByPart.get(part.id) ?? 0;
}

export type OrderStatus = 'open' | 'partial' | 'received' | 'cancelled';

export const ORDER_STATUS_LABEL: Record<OrderStatus, string> = {
  open: 'Open',
  partial: 'Partly received',
  received: 'Received',
  cancelled: 'Cancelled',
};

/** Derived: cancelled flag, else received once every line is fully received (an empty order is open). */
export function orderStatus(c: Catalog, order: PurchaseOrder): OrderStatus {
  if (order.cancelled) return 'cancelled';
  const lines = c.linesByOrder.get(order.id) ?? [];
  if (lines.length && lines.every((l) => l.received >= l.quantity)) return 'received';
  return lines.some((l) => l.received > 0) ? 'partial' : 'open';
}

/** Units still to arrive on an order (0 for cancelled orders). */
export function outstanding(c: Catalog, order: PurchaseOrder): number {
  if (order.cancelled) return 0;
  return (c.linesByOrder.get(order.id) ?? []).reduce((n, l) => n + Math.max(0, l.quantity - l.received), 0);
}

/** Today's date as YYYY-MM-DD in local time. */
export function today(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** Open (or partly received) and the expected date has passed. */
export function isOverdue(c: Catalog, order: PurchaseOrder): boolean {
  const s = orderStatus(c, order);
  return (s === 'open' || s === 'partial') && !!order.expectedOn && order.expectedOn < today();
}
