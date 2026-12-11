/**
 * Part search and BOM parsing/matching for the web UI. Mirrors the CLI (search.rs,
 * requirements.rs, resolve.rs) so a BOM matches the same parts in both.
 */

import type { Part } from './module_bindings/types';
import type { Catalog } from './state';
import { parseValue, partHasValue, type Value } from './value';

const norm = (s: string) => s.trim().replace(/\s+/g, ' ').toLowerCase();

function haystack(c: Catalog, p: Part): string {
  return [p.name, p.mpn, p.value, p.package, p.description, p.notes, c.manufacturerById.get(p.manufacturerId)?.name ?? '', c.types.pathName(p.partTypeId)]
    .join('\n')
    .toLowerCase();
}

interface Term {
  text: string;
  value: Value | null;
}

const terms = (query: string): Term[] =>
  query
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .map((text) => ({ text, value: parseValue(text) }));

/**
 * Parts where every word of `query` appears in the name, part number, value, package,
 * description, notes, manufacturer or type (a value word also matches an equal value written
 * differently: "4k7" finds 4.7kΩ). Parts with more words in their name/part number come first.
 */
export function searchParts(c: Catalog, query: string, pool: Part[] = c.parts): Part[] {
  const t = terms(query);
  if (!t.length) return pool;
  const scored: [Part, number][] = [];
  for (const p of pool) {
    const hay = haystack(c, p);
    if (!t.every((term) => hay.includes(term.text) || (term.value && partHasValue(p.value, term.value)))) continue;
    const id = `${p.name}\n${p.mpn}`.toLowerCase();
    scored.push([p, t.filter((term) => id.includes(term.text)).length]);
  }
  return scored.sort((a, b) => b[1] - a[1] || a[0].name.localeCompare(b[0].name, undefined, { numeric: true })).map(([p]) => p);
}

// ---------------------------------------------------------------------------------------------
// Matching one reference to a part

export type MatchedBy = 'id' | 'exact' | 'value' | 'partial' | 'search';
export type Match = { kind: 'found'; part: Part; by: MatchedBy } | { kind: 'ambiguous'; candidates: Part[] } | { kind: 'missing' };

function pick(list: Part[], by: MatchedBy): Match | null {
  if (list.length === 1) return { kind: 'found', part: list[0], by };
  if (list.length > 1) return { kind: 'ambiguous', candidates: list };
  return null;
}

/** "10k 0805" → parts with value 10k that also contain "0805" (package size tokens aren't values). */
function matchByValue(c: Catalog, raw: string): Part[] {
  const words = raw.trim().split(/\s+/);
  let values = words
    .map((w, i) => ({ i, w, v: /^0[0-9]/.test(w) ? null : parseValue(w) }))
    .filter((x): x is { i: number; w: string; v: Value } => !!x.v);
  if (values.length > 1) values = values.filter((x) => /[^0-9.]/.test(x.w));
  if (values.length !== 1) return [];
  const { i, v } = values[0];
  const rest = words.filter((_, j) => j !== i).join(' ');
  const withValue = c.parts.filter((p) => partHasValue(p.value, v));
  return rest ? searchParts(c, rest, withValue) : withValue;
}

/** Id ("#12"), exact name/part number, value, unique substring, unique search hit. Never guesses. */
export function matchPart(c: Catalog, reference: string): Match {
  const raw = reference.trim();
  if (!raw) return { kind: 'missing' };
  const hashId = /^#(\d+)$/.exec(raw);
  if (hashId) {
    const p = c.partById.get(BigInt(hashId[1]));
    return p ? { kind: 'found', part: p, by: 'id' } : { kind: 'missing' };
  }
  const n = norm(raw);
  const exact = c.parts.filter((p) => norm(p.name) === n || (p.mpn && norm(p.mpn) === n));
  if (/^\d+$/.test(raw)) {
    const byId = c.partById.get(BigInt(raw));
    if (byId && !exact.includes(byId)) exact.unshift(byId);
  }
  return (
    pick(exact, 'exact') ??
    pick(matchByValue(c, raw), 'value') ??
    pick(
      c.parts.filter((p) => norm(p.name).includes(n) || (p.mpn && norm(p.mpn).includes(n))),
      'partial',
    ) ??
    pick(searchParts(c, raw), 'search') ?? { kind: 'missing' }
  );
}

// ---------------------------------------------------------------------------------------------
// Requirement lists: "3 ESP32-S3" lines, or a BOM CSV from KiCad / EasyEDA / JLCPCB

export interface Requirement {
  line: number;
  reference: string;
  quantity: number;
  notes: string;
  /** Tried in order when `reference` matches nothing (BOM rows: value + package, then value). */
  fallbacks: string[];
}

function parseLine(text: string, line: number): Requirement | null {
  let body = text.trim();
  if (!body || body === '#' || body.startsWith('# ')) return null;
  let notes = '';
  const dash = body.indexOf(' -- ');
  if (dash >= 0) {
    notes = body.slice(dash + 4).trim();
    body = body.slice(0, dash).trim();
  }
  // "<qty>[x] <part>": the quantity must be followed by whitespace, so "2N2222" stays a reference.
  const m = /^(\d+)\s*[xX×]?\s+(.+)$/.exec(body);
  const qtyOk = m && (/^\d+\s/.test(body) || /^\d+\s*[xX×]\s/.test(body));
  return m && qtyOk ? { line, reference: m[2].trim(), quantity: Math.max(1, Number(m[1])), notes, fallbacks: [] } : { line, reference: body, quantity: 1, notes, fallbacks: [] };
}

/** Minimal CSV parser (quoted fields, doubled quotes, any delimiter). */
export function parseCsv(text: string, delim = ','): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted) {
      if (ch === '"' && text[i + 1] === '"') (field += '"'), i++;
      else if (ch === '"') quoted = false;
      else field += ch;
    } else if (ch === '"') quoted = true;
    else if (ch === delim) row.push(field), (field = '');
    else if (ch === '\n' || ch === '\r') {
      if (ch === '\r' && text[i + 1] === '\n') i++;
      row.push(field);
      rows.push(row);
      (row = []), (field = '');
    } else field += ch;
  }
  if (field || row.length) row.push(field), rows.push(row);
  return rows.filter((r) => r.some((f) => f.trim()));
}

type BomCol = 'qty' | 'refs' | 'value' | 'mpn' | 'footprint' | 'dnp';

function bomColumn(header: string): BomCol | null {
  const h = header.toLowerCase().replace(/[^a-z0-9]/g, '');
  if (['qty', 'quantity', 'count'].includes(h)) return 'qty';
  if (['reference', 'references', 'designator', 'designators', 'ref', 'refs'].includes(h)) return 'refs';
  if (['value', 'comment', 'name', 'val'].includes(h)) return 'value';
  if (['mpn', 'manufacturerpart', 'manufacturerpartnumber', 'mfrpart', 'mfrpartnumber', 'mfrno', 'partnumber', 'lcscpart', 'lcscpartnumber', 'lcsc', 'supplierpart'].includes(h)) return 'mpn';
  if (['footprint', 'package'].includes(h)) return 'footprint';
  if (['dnp', 'donotpopulate', 'exclude'].includes(h)) return 'dnp';
  return null;
}

/** "Resistor_SMD:R_0805_2012Metric" → "0805", "Package_TO_SOT_SMD:SOT-23" → "SOT-23", THT libs → "THT". */
export function packageFromFootprint(footprint: string): string {
  const f = footprint.trim();
  const size = ['01005', '0201', '0402', '0603', '0805', '1206', '1210', '1812', '2010', '2512'].find((s) => f.split(/[^A-Za-z0-9]/).includes(s));
  if (size) return size;
  const [lib, name] = f.includes(':') ? f.split(':', 2) : ['', f];
  if (lib.toUpperCase().includes('THT') && !name.toUpperCase().startsWith('DIP')) return 'THT';
  return name.split('_')[0].trim();
}

function parseBom(text: string): Requirement[] | null {
  const header = text.split(/\r?\n/).find((l) => l.trim());
  if (!header) return null;
  const delim = [',', ';', '\t'].sort((a, b) => header.split(b).length - header.split(a).length)[0];
  if (!header.includes(delim)) return null;
  const [head, ...rows] = parseCsv(text.replace(/^﻿/, ''), delim);
  const cols = head.map(bomColumn);
  const has = (c: BomCol) => cols.includes(c);
  if (!(has('value') || has('mpn')) || !(has('qty') || has('refs'))) return null;
  const out: Requirement[] = [];
  rows.forEach((r, i) => {
    const get = (c: BomCol) => cols.map((h, j) => (h === c ? (r[j] ?? '').trim() : '')).find(Boolean) ?? '';
    const dnp = get('dnp').toLowerCase();
    if (dnp && !['0', 'no', 'false', 'n'].includes(dnp)) return;
    const value = get('value');
    const mpn = get('mpn');
    if (!value && !mpn) return;
    const refs = get('refs').split(/[\s,;]+/).filter(Boolean);
    const quantity = Math.max(1, Number(get('qty')) || refs.length || 1);
    const pkg = packageFromFootprint(get('footprint'));
    const candidates = [mpn, pkg && value ? `${value} ${pkg}` : value, value].filter((s, j, all) => s && all.indexOf(s) === j);
    out.push({ line: i + 2, reference: candidates[0], quantity, notes: refs.join(' '), fallbacks: candidates.slice(1) });
  });
  return out;
}

/** Requirement lines ("3 ESP32-S3", "10x 2N2222", "2 AMS1117 -- 3.3V rail") or a BOM CSV. */
export function parseRequirements(text: string): Requirement[] {
  const bom = parseBom(text);
  if (bom) return bom;
  return text
    .split(/\r?\n/)
    .map((l, i) => parseLine(l, i + 1))
    .filter((r): r is Requirement => !!r);
}

/** Matches a requirement, trying its fallbacks while nothing matches. */
export function matchRequirement(c: Catalog, r: Requirement): Match {
  let m = matchPart(c, r.reference);
  for (const alt of r.fallbacks) {
    if (m.kind !== 'missing') break;
    m = matchPart(c, alt);
  }
  return m;
}
