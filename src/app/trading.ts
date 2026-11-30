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

/** Futures: contracts for `margin` (the order size, money of the account) at `leverage`: value = margin × leverage,
 * one contract is worth price × contract size. Floored to whole contracts (or the size step). "0" when too small. */
export function futContracts(margin: number, leverage: number, price: number, contract: number, sizeInc: string): string {
  if (!(margin > 0) || !(leverage >= 1) || !(price > 0) || !(contract > 0)) return "0";
  return floorTo((margin * leverage) / (price * contract), sizeInc || "1");
}
/** Futures: smallest order size (margin) that buys one contract at `leverage`. */
export function futMinMargin(leverage: number, price: number, contract: number): number {
  return leverage >= 1 && price > 0 && contract > 0 ? (price * contract) / leverage : 0;
}
/** Leverage to use: the saved one for the pair, else 5×, never above the venue's maximum. */
export function pickLeverage(saved: number | undefined, max: number | null | undefined): number {
  const top = Math.max(1, Math.floor(max ?? 10));
  return Math.max(1, Math.min(top, Math.round(saved ?? Math.min(5, top))));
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

/** An order grid (up to 10 saved): `equal` = the same % between orders, `cascade` = the listed % distances from the
 * first order (e.g. 1, 3, 7). Sizes: the first order's amount, each next one × `grow` (1 = equal). */
export interface Grid {
  name: string; type: "equal" | "cascade"; count: number; step: number; steps: string; first: number | null; grow: number;
  /** cloud: the orders wait in the app and go to the book only when the price is within `trigger` % of them */
  cloud?: boolean; trigger?: number;
  /** minutes until unfilled orders are cancelled (0 / missing = never) */
  ttl?: number;
  /** the grid's own TP / SL (% from each order's fill), not the trading bar's (owner 2026-11-26) */
  tpOn?: boolean; tp?: number; slOn?: boolean; sl?: number;
  /** when every order of one grid has filled (a strong spike took them all): merge them into one position with TP / SL from the average */
  merge?: boolean;
  /** trailing TP: from `ttpAct` % profit the fixed TP is dropped and the stop follows the best price at `ttpDist` % */
  ttpOn?: boolean; ttpAct?: number; ttpDist?: number;
  /** trailing SL: from `tslAct` % profit the stop follows the best price at `tslDist` % (the fixed TP stays) */
  tslOn?: boolean; tslAct?: number; tslDist?: number;
}
/** The grid's stops with their defaults (TP 1 % on, SL off). */
export function gridStops(g: Grid): TpSl { return { tpOn: g.tpOn ?? true, tp: g.tp ?? 1, slOn: g.slOn ?? false, sl: g.sl ?? 1 }; }

/** What a grid position's stops should become now (undefined = leave as is). `best`: the best price since it opened
 * (highest for a long, lowest for a short). Stops only ever move in the position's favour. */
export function gridTrail(g: Grid, p: { entry: number; tp: number | null; sl: number | null; short: boolean }, best: number): { tp?: null; sl?: number } {
  if (!(p.entry > 0) || !(best > 0)) return {};
  const profit = p.short ? (p.entry / best - 1) * 100 : (best / p.entry - 1) * 100;
  const out: { tp?: null; sl?: number } = {};
  let sl: number | null = p.sl;
  const follow = (dist: number) => {
    const s = p.short ? best * (1 + dist / 100) : best * (1 - dist / 100);
    if (sl === null || (p.short ? s < sl : s > sl)) sl = s;
  };
  if (g.ttpOn && profit >= (g.ttpAct ?? g.tp ?? 1)) { if (p.tp !== null) out.tp = null; follow(g.ttpDist ?? 0.3); }
  if (g.tslOn && profit >= (g.tslAct ?? 1)) follow(g.tslDist ?? 1);
  if (sl !== null && sl !== p.sl && (p.sl === null || Math.abs(sl - p.sl) / p.sl > 0.0002)) out.sl = sl;
  return out;
}
/** "grid:<n>:<batch>" → the grid's number (1-based) and the batch, or null. */
export function gridSource(src: string | undefined): { n: number; batch: string } | null {
  const m = /^grid:(\d+):([A-Za-z0-9_-]+)$/.exec(src ?? "");
  return m ? { n: +m[1], batch: m[2] } : null;
}
/** Trigger price of a cloud order `pct` % nearer to the market than its price (buy: above, sell: below). */
export const cloudTrigger = (side: "buy" | "sell", price: number, pct: number) => price * (side === "buy" ? 1 + pct / 100 : 1 - pct / 100);
export const MAX_GRIDS = 10;
export const DEFAULT_GRIDS: Grid[] = [
  { name: "", type: "equal", count: 5, step: 1, steps: "1, 3, 7, 15", first: null, grow: 1 },
  { name: "", type: "cascade", count: 5, step: 1, steps: "1, 3, 7, 15", first: null, grow: 1.5 },
];

export function isGrid(v: unknown): v is Grid {
  if (typeof v !== "object" || v === null) return false;
  const g = v as Record<string, unknown>;
  return typeof g.name === "string" && (g.type === "equal" || g.type === "cascade") && typeof g.count === "number" && typeof g.step === "number"
    && typeof g.steps === "string" && (g.first === null || typeof g.first === "number") && typeof g.grow === "number";
}

/** Distances (%) of the grid's orders from the clicked price; the first order is at the price itself. */
export function gridOffsets(g: Grid): number[] {
  if (g.type === "equal") {
    const n = Math.max(1, Math.min(20, Math.round(g.count)));
    return Array.from({ length: n }, (_, i) => i * Math.max(0, g.step));
  }
  const steps = g.steps.split(/[;,\s]+/).map((x) => +x.replace(",", ".")).filter((x) => Number.isFinite(x) && x > 0 && x < 100).slice(0, 19);
  return [0, ...steps];
}

/** Orders of a grid placed at `price`: buys go down from it, sells go up. Amounts in quote currency. */
export function gridOrders(g: Grid, side: "buy" | "sell", price: number, defaultSize: number): { price: number; quote: number }[] {
  const first = g.first && g.first > 0 ? g.first : defaultSize;
  const grow = g.grow > 0 ? Math.min(g.grow, 10) : 1;
  return gridOffsets(g).map((off, i) => ({ price: side === "buy" ? price * (1 - off / 100) : price * (1 + off / 100), quote: first * grow ** i }))
    .filter((o) => o.price > 0);
}

/** Display name of a grid: its own or "<word> N". */
export const gridName = (g: Grid, i: number, word: string) => g.name.trim() || `${word} ${i + 1}`;
