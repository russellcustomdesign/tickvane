// Pure candle-list logic shared by the feed hook and the chart (unit-tested).
export type WireCandle = [startS: number, open: string, high: string, low: string, close: string, volume: string, complete: boolean];

/** Merge a tail (last candles) into the full list, oldest first. Older unknown candles are ignored. */
export function mergeTail(all: WireCandle[], tail: WireCandle[]): WireCandle[] {
  if (all.length === 0) return tail;
  const out = all.slice();
  for (const c of tail) {
    const last = out[out.length - 1];
    if (c[0] === last[0]) out[out.length - 1] = c;
    else if (c[0] > last[0]) out.push(c);
    else {
      const i = out.findIndex((x) => x[0] === c[0]);
      if (i >= 0) out[i] = c;
    }
  }
  return out;
}

export interface ChartPlan { full: boolean; updates: WireCandle[] }

/**
 * Decide how to push candles into the chart. The chart library only accepts `update` for the newest bar
 * or a later one; anything else needs a full `setData` (this was the first-run blank-window bug).
 */
export function planChartUpdate(candles: WireCandle[], version: number, shownVersion: number, firstTime: number, lastTime: number): ChartPlan {
  if (candles.length === 0) return { full: false, updates: [] };
  if (version !== shownVersion || candles[0][0] !== firstTime) return { full: true, updates: [] };
  return { full: false, updates: candles.slice(-2).filter((c) => c[0] >= lastTime) };
}

/** Append new ticks (index > last index), keep at most `cap`. */
export function mergeTicks<T extends [number, ...unknown[]]>(all: T[], tail: T[], cap = TICK_CAP): T[] {
  const last = all.length ? all[all.length - 1][0] : -1;
  const add = tail.filter((t) => t[0] > last);
  if (add.length === 0) return all;
  const out = all.concat(add);
  return out.length > cap ? out.slice(out.length - cap) : out;
}

/** Trades kept in the window for the tape (same as the core's ring). */
export const TICK_CAP = 200_000;

/** A full tick refresh: keep the older history we already have when the refresh continues it; otherwise take the refresh. */
export function mergeFullTicks<T extends [number, ...unknown[]]>(all: T[], full: T[], cap = TICK_CAP): T[] {
  if (all.length === 0 || full.length === 0) return full.length ? full : all;
  const first = full[0][0], have0 = all[0][0], haveN = all[all.length - 1][0];
  if (first > have0 && first <= haveN + 1) return mergeTicks(all, full, cap);
  return full;
}

/** Candles strictly ascending by time (the chart refuses equal or falling times): sort, keep the last per time. */
export function ascending(c: WireCandle[]): WireCandle[] {
  let ok = true;
  for (let i = 1; i < c.length; i++) if (c[i][0] <= c[i - 1][0]) { ok = false; break; }
  if (ok) return c;
  const m = new Map<number, WireCandle>();
  for (const x of c) m.set(x[0], x);
  return [...m.values()].sort((a, b) => a[0] - b[0]);
}
