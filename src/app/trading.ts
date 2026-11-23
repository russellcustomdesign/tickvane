// Order size and chart-order helpers (pure). Sizes are entered in the quote currency (e.g. 25 USD).
import { floorTo } from "./demo-logic.ts";

export const DEFAULT_SIZE_PRESETS = [15, 25, 50, 100];

export function isPresets(v: unknown): v is number[] {
  return Array.isArray(v) && v.length === 4 && v.every((x) => typeof x === "number" && x > 0 && x <= 10_000_000);
}

/** Base amount for `quoteAmount` at `price`, floored to the base increment. "0" when it rounds to nothing. */
export function baseSize(quoteAmount: number, price: number, baseInc: string): string {
  if (!(quoteAmount > 0) || !(price > 0)) return "0";
  return floorTo(quoteAmount / price, baseInc);
}

/** Open order of `side` on `product` nearest to `price` (the one a "move" hotkey moves). */
export function nearestOrder<T extends { product: string; side: string; price: string | null }>(orders: T[], product: string, side: "buy" | "sell", price: number): T | null {
  let best: T | null = null, dist = Infinity;
  for (const o of orders) {
    if (o.product !== product || o.side !== side || o.price === null) continue;
    const dd = Math.abs(+o.price - price);
    if (dd < dist) { dist = dd; best = o; }
  }
  return best;
}

/** Up to 12 open pairs; adding an open pair just selects it. */
export function addTab(tabs: string[], id: string, max = 12): string[] {
  if (tabs.includes(id)) return tabs;
  const next = [...tabs, id];
  return next.length > max ? next.slice(next.length - max) : next;
}
/** Close a tab; returns the new list and which pair to show (neighbour of the closed active one). The last tab stays. */
export function closeTab(tabs: string[], id: string, active: string): { tabs: string[]; active: string } {
  if (tabs.length <= 1 || !tabs.includes(id)) return { tabs, active };
  const i = tabs.indexOf(id);
  const next = tabs.filter((x) => x !== id);
  return { tabs: next, active: id === active ? next[Math.min(i, next.length - 1)] : active };
}
export function isTabs(v: unknown): v is string[] {
  return Array.isArray(v) && v.length >= 1 && v.length <= 12 && v.every((x) => typeof x === "string" && /^[A-Z0-9]{1,12}-[A-Z0-9]{1,12}$/.test(x));
}

/** Automatic take-profit / stop-loss for new buy positions, in % of the entry price. */
export interface TpSl { tpOn: boolean; tp: number; slOn: boolean; sl: number }
export const DEFAULT_TPSL: TpSl = { tpOn: false, tp: 1, slOn: false, sl: 5 };
export function isTpSl(v: unknown): v is TpSl {
  const o = v as TpSl;
  return typeof v === "object" && v !== null && typeof o.tpOn === "boolean" && typeof o.slOn === "boolean"
    && typeof o.tp === "number" && o.tp > 0 && o.tp <= 1000 && typeof o.sl === "number" && o.sl > 0 && o.sl < 100;
}
/** "1.5" % → "0.015" (ratio for the engine); null when off. */
export function pctRatio(on: boolean, pct: number): string | null {
  if (!on || !(pct > 0)) return null;
  return (pct / 100).toFixed(6).replace(/\.?0+$/, "");
}
/** Position whose TP (or SL) line is nearest to `price`; positions without one count by entry. */
export function nearestPosition<T extends { id: number; product: string; entry: string | null; tp: string | null; sl: string | null }>(ps: T[], product: string, which: "tp" | "sl", price: number): T | null {
  let best: T | null = null, dist = Infinity;
  for (const p of ps) {
    if (p.product !== product) continue;
    const ref = p[which] ?? p.entry;
    if (ref === null) continue;
    const dd = Math.abs(+ref - price);
    if (dd < dist) { dist = dd; best = p; }
  }
  return best;
}
