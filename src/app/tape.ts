// Pure helpers for the tick tape (block `tick-chart`): grouping trades into time slots, dot size, axis steps.
/** [trade index, time ms, price, size, aggressor "b" | "s" | ""] */
export type WireTick = [number, number, string, string, string];

export interface Slot {
  ms: number;
  /** indexes into the ticks array */
  from: number;
  to: number;
  buy: number;
  sell: number;
}

/** Trades with the same exchange millisecond share one x position, so a sweep through many levels shows as a vertical streak. */
export function buildSlots(ticks: WireTick[]): Slot[] {
  const out: Slot[] = [];
  for (let i = 0; i < ticks.length; i++) {
    const [, ms, , size, side] = ticks[i];
    const v = +size; // geometry only, not a money path
    let s = out[out.length - 1];
    if (!s || s.ms !== ms) { s = { ms, from: i, to: i, buy: 0, sell: 0 }; out.push(s); }
    s.to = i;
    if (side === "s") s.sell += v; else s.buy += v;
  }
  return out;
}

/** Dot radius by trade size against the 99th percentile of sizes on screen (sqrt scale, so area ~ size):
 * ordinary trades stay small (1.5–8.5 px); only trades above the 99th percentile grow past that, up to 12 px. */
export function dotRadius(size: number, p99: number): number {
  if (!(size > 0) || !(p99 > 0)) return 1.5;
  const k = size / p99;
  return k <= 1 ? 1.5 + 7 * Math.sqrt(k) : Math.min(12, 8.5 + 1.5 * Math.log2(k));
}

/** q-th quantile (0..1) of a list; 0 for an empty list. */
export function quantile(xs: number[], q: number): number {
  if (xs.length === 0) return 0;
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.max(0, Math.floor(q * (s.length - 1))))];
}

export function median(xs: number[]): number {
  if (xs.length === 0) return 0;
  const s = [...xs].sort((a, b) => a - b);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

/** A "nice" grid step (1, 2, 2.5, 5 × 10^k) giving about `target` lines over `span`. */
export function niceStep(span: number, target: number): number {
  if (!(span > 0) || target <= 0) return 1;
  const raw = span / target;
  const p = 10 ** Math.floor(Math.log10(raw));
  for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= raw) return m * p;
  return 10 * p;
}

/** Compact size label: 1234 → 1.23K, 1500000 → 1.5M. */
export function compact(locale: string, v: number): string {
  return new Intl.NumberFormat(locale, { notation: "compact", maximumFractionDigits: 2 }).format(v);
}

/** Book levels that stand out: size ≥ `k` × median of the shown levels; at most `max`, biggest first. */
export function walls(levels: { price: number; size: number }[], k = 4, max = 4): { price: number; size: number }[] {
  const m = median(levels.map((l) => l.size));
  if (!(m > 0)) return [];
  return levels.filter((l) => l.size >= k * m).sort((a, b) => b.size - a.size).slice(0, max);
}
