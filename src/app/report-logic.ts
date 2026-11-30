// Strategy report math (pure): per strategy trades, winners, net, average, best, worst, profit factor, open positions.
import type { Report } from "./strategies.ts";

export type Period = "today" | "7d" | "30d" | "all";
export interface Row { strategy: string; trades: number; wins: number; winRate: number; net: number; avg: number; best: number; worst: number; pf: number | null; open: number }

const inPeriod = (ts: number, p: Period, now: number) => {
  if (p === "all") return true;
  if (p === "today") { const d = new Date(now); d.setHours(0, 0, 0, 0); return ts >= d.getTime(); }
  return ts >= now - (p === "7d" ? 7 : 30) * 86_400_000;
};

/** Rows sorted by net result, best first; strategies with only open positions are listed too. */
export function summarize(r: Report, p: Period, now: number): Row[] {
  const by = new Map<string, Row>();
  const row = (id: string) => { let x = by.get(id); if (!x) { x = { strategy: id, trades: 0, wins: 0, winRate: 0, net: 0, avg: 0, best: -Infinity, worst: Infinity, pf: null, open: 0 }; by.set(id, x); } return x; };
  const gross = new Map<string, [number, number]>();
  for (const t of r.trades) {
    if (!inPeriod(t.closed, p, now)) continue;
    const v = +t.pnl;
    if (!Number.isFinite(v)) continue;
    const x = row(t.strategy);
    x.trades++; x.net += v; if (v > 0) x.wins++;
    x.best = Math.max(x.best, v); x.worst = Math.min(x.worst, v);
    const g = gross.get(t.strategy) ?? [0, 0];
    if (v > 0) g[0] += v; else g[1] -= v;
    gross.set(t.strategy, g);
  }
  for (const o of r.open) row(o.strategy).open++;
  for (const x of by.values()) {
    x.winRate = x.trades ? (x.wins / x.trades) * 100 : 0;
    x.avg = x.trades ? x.net / x.trades : 0;
    if (!x.trades) { x.best = 0; x.worst = 0; }
    const g = gross.get(x.strategy);
    x.pf = g && g[1] > 0 ? g[0] / g[1] : null;
  }
  return [...by.values()].sort((a, b) => b.net - a.net);
}
summarize.inPeriod = inPeriod;

/** One coin across every strategy: trades, winners, net, average MFE / MAE (how far the price went for / against). */
export interface CoinRow { product: string; trades: number; wins: number; winRate: number; net: number; avg: number; mfe: number | null; mae: number | null; open: number }
export function byCoin(r: Report, p: Period, now: number): CoinRow[] {
  const by = new Map<string, CoinRow & { nm: number; sm: number; na: number; sa: number }>();
  const row = (id: string) => { let x = by.get(id); if (!x) { x = { product: id, trades: 0, wins: 0, winRate: 0, net: 0, avg: 0, mfe: null, mae: null, open: 0, nm: 0, sm: 0, na: 0, sa: 0 }; by.set(id, x); } return x; };
  for (const t of r.trades) {
    if (!inPeriod(t.closed, p, now)) continue;
    const v = +t.pnl;
    if (!Number.isFinite(v)) continue;
    const x = row(t.product);
    x.trades++; x.net += v; if (v > 0) x.wins++;
    if (typeof t.mfe === "number") { x.nm++; x.sm += t.mfe; }
    if (typeof t.mae === "number") { x.na++; x.sa += t.mae; }
  }
  for (const o of r.open) row(o.product).open++;
  return [...by.values()].map(({ nm, sm, na, sa, ...x }) => ({ ...x, winRate: x.trades ? (x.wins / x.trades) * 100 : 0, avg: x.trades ? x.net / x.trades : 0, mfe: nm ? sm / nm : null, mae: na ? sa / na : null }))
    .sort((a, b) => b.trades - a.trades || b.net - a.net);
}

/** Why a position closed, from the engine's reason: target, stop, the strategy's rule (time stop, formula, exit
 * conditions), panic, or by hand. */
export function exitKind(reason: string): "tp" | "sl" | "time_stop" | "sell_ema" | "grid_tp" | "rule" | "panic" | "manual" {
  const r = reason.trim();
  if (r === "tp") return "tp";
  if (r === "sl") return "sl";
  if (r === "panic") return "panic";
  if (r.includes("time_stop")) return "time_stop";
  if (r.includes("sell_ema")) return "sell_ema";
  if (r.includes("grid_tp")) return "grid_tp";
  if (r.startsWith("strategy:")) return "rule";
  return "manual";
}

type T = (k: string, v?: Record<string, string | number>) => string;
/** A strategy's reason note "key|a=1;b=2" in the owner's language (unknown notes stay as they are). */
export function reasonText(note: string, t: T): string {
  const m = /^([a-z_]+)\|(.*)$/.exec(note.trim());
  if (!m) return note;
  const args: Record<string, string> = {};
  for (const kv of m[2].split(";")) { const i = kv.indexOf("="); if (i > 0) args[kv.slice(0, i)] = kv.slice(i + 1); }
  const key = `reason.${m[1]}`;
  const out = t(key, args);
  return out === key ? note : out;
}
/** Every "key|args" note inside a log line, translated. */
export const humanNotes = (text: string, t: T) => text.replace(/\b([a-z_]+\|[^·]*)/g, (x) => reasonText(x.trim(), t) + (x.endsWith(" ") ? " " : ""));
