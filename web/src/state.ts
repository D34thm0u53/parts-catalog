import type { DbConnection } from './module_bindings';
import type { Location, Manufacturer, Part, PartType, PartUsage, Project, ProjectStatus } from './module_bindings/types';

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
  /** Units of each part assigned to projects. */
  usedByPart: Map<bigint, number>;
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
  for (const u of usages) usedByPart.set(u.partId, (usedByPart.get(u.partId) ?? 0) + u.quantity);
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
  };
}

/** Owned minus assigned to projects (negative = over-allocated). */
export function available(c: Catalog, part: Part): number {
  return part.quantity - (c.usedByPart.get(part.id) ?? 0);
}
