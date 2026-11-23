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
