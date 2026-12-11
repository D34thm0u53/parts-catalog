/**
 * Electrical values as hobbyists write them ("10k", "10kΩ", "4k7", "100nF", "0.1µ", "4R7",
 * "1Meg", "3.3V"), normalised so equal values compare equal. Same rules as the CLI's value.rs.
 */

export interface Value {
  number: number;
  unit: string | null;
}

const UNITS: [string, string][] = [
  ['ohms', 'ohm'],
  ['ohm', 'ohm'],
  ['ω', 'ohm'],
  ['hz', 'Hz'],
  ['f', 'F'],
  ['h', 'H'],
  ['v', 'V'],
  ['a', 'A'],
  ['w', 'W'],
];

const MULTIPLIERS: Record<string, number> = {
  p: 1e-12,
  n: 1e-9,
  u: 1e-6,
  'µ': 1e-6,
  'μ': 1e-6,
  m: 1e-3,
  r: 1,
  R: 1,
  k: 1e3,
  K: 1e3,
  M: 1e6,
  G: 1e9,
};

/** Parses one value token, or null if it isn't clearly a value (part numbers like "2N2222" aren't). */
export function parseValue(text: string): Value | null {
  let s = text.trim().replace(/\s+/g, '');
  if (!s || !/^[0-9.]/.test(s)) return null;
  const lower = s.toLowerCase();
  let unit: string | null = null;
  for (const [suffix, name] of UNITS) {
    if (lower.endsWith(suffix) && s.length > suffix.length) {
      s = s.slice(0, s.length - suffix.length);
      unit = name;
      break;
    }
  }
  if (s.toLowerCase().endsWith('meg')) s = `${s.slice(0, -3)}M`;
  if (!unit && /[rR]/.test(s)) unit = 'ohm';

  const m = /^([0-9]*\.?[0-9]*)(.*)$/.exec(s);
  if (!m || !m[1] || m[1] === '.') return null;
  const [, num, rest] = m;
  let n: number;
  if (!rest) {
    n = Number(num);
  } else {
    const factor = MULTIPLIERS[rest[0]];
    if (factor === undefined) return null;
    const tail = rest.slice(1);
    if (!tail) n = Number(num) * factor;
    else {
      // "4k7" = 4.7k: whole-number prefix, up to 3 digits after the multiplier.
      if (num.includes('.') || tail.length > 3 || !/^[0-9]+$/.test(tail)) return null;
      n = Number(`${num}.${tail}`) * factor;
    }
  }
  return Number.isFinite(n) ? { number: n, unit } : null;
}

/** Same number (to 6 significant digits) and no conflicting units. */
export function sameValue(a: Value, b: Value): boolean {
  const close = a.number === 0 || b.number === 0 ? a.number === b.number : Math.abs((a.number - b.number) / Math.max(Math.abs(a.number), Math.abs(b.number))) < 1e-6;
  return close && (!a.unit || !b.unit || a.unit === b.unit);
}

/** True if the part's value field equals `v`. */
export function partHasValue(partValue: string, v: Value): boolean {
  const pv = parseValue(partValue);
  return !!pv && sameValue(pv, v);
}
