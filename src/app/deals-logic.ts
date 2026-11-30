// «Отчёты» window, trades list (pure logic, owner 2026-11-28): every closed trade with all its numbers, sorted by
// any column, narrowed by any number of conditions (trade fields, the coin's market-analysis numbers at open or at
// close, dates, strategy, type, horizon, side, why it closed), and the trades of a filter can be deleted.
import type { ReportTrade } from "./strategies.ts";
import { exitKind } from "./report-logic.ts";

/** flt: the strategy's saved filters ("own,ai-c-up,ai-c-trend"). */
export interface Names { [id: string]: { name: string; type: string; flt?: string } }

/** Columns of the trade itself. Analysis numbers are "in.<field>" (at open) and "out.<field>" (at close). */
export const TRADE_COLS = ["no", "closed", "opened", "dur", "pair", "strategy", "type", "horizon", "flt", "side", "entry", "exitp", "qty", "usd", "pnl", "pnlp", "mfe", "mfe_t", "mae", "mae_t", "first", "why_in", "exit"] as const;
/** Columns that hold text (compared as text; the rest are numbers, dates in ms). */
export const TEXT_COLS = new Set(["pair", "strategy", "type", "horizon", "flt", "side", "first", "why_in", "exit"]);
export const DATE_COLS = new Set(["closed", "opened"]);

export const dealKey = (x: ReportTrade) => `${x.id}-${x.closed}`;

/** The horizon written in an AI strategy's name: «ИИ (скальп 1–15м): …» → scalp. */
export function horizonOf(name: string): "" | "scalp" | "intraday" | "swing" {
  const m = /\((скальп|интрадей|свинг|scalp|intraday|swing)/i.exec(name);
  if (!m) return "";
  const w = m[1].toLowerCase();
  return w.startsWith("ска") || w === "scalp" ? "scalp" : w.startsWith("инт") || w === "intraday" ? "intraday" : "swing";
}

/** Who opened it: a strategy, a grid of the manual trading, or by hand. */
export function kindOf(x: ReportTrade, names: Names): string {
  if (x.strategy) return names[x.strategy]?.type || "strategy";
  return (x.source ?? "").startsWith("grid:") ? "grid" : "manual";
}

/** One value of a trade for a column; null = not known. */
export function dealValue(x: ReportTrade, k: string, names: Names): number | string | null {
  const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);
  if (k.startsWith("in.")) return num(x.in?.[k.slice(3)]);
  if (k.startsWith("out.")) return num(x.out?.[k.slice(4)]);
  const entry = +x.entry, qty = +x.qty, pnl = +x.pnl;
  switch (k) {
    case "no": return x.id;
    case "closed": return x.closed;
    case "opened": return x.opened;
    case "dur": return (x.closed - x.opened) / 60_000;
    case "pair": return x.product;
    case "strategy": return x.strategy ? names[x.strategy]?.name || x.strategy : "";
    case "type": return kindOf(x, names);
    case "horizon": return horizonOf(names[x.strategy]?.name ?? "");
    // the common filters the strategy runs on (owner 2026-11-29: «видно, какой из них помогает»)
    case "flt": return (names[x.strategy]?.flt ?? "").split(",").map((f) => f.trim()).filter((f) => f.startsWith("ai-c-")).join(", ");
    case "side": return x.short ? "short" : "long";
    case "entry": return num(entry);
    case "exitp": return num(+x.exit);
    case "qty": return num(qty);
    case "usd": return num(entry * qty);
    case "pnl": return num(pnl);
    case "pnlp": return entry > 0 && qty > 0 ? num((pnl / (entry * qty)) * 100) : null;
    case "mfe": return num(x.mfe);
    // owner 2026-11-30: when the best and the worst price came (seconds after the entry), and which came first
    case "mfe_t": return num(x.mfe_s);
    case "mae_t": return num(x.mae_s);
    case "first": return x.mfe_s == null || x.mae_s == null ? null : x.mfe_s < x.mae_s ? "plus" : x.mae_s < x.mfe_s ? "minus" : "same";
    case "mae": return num(x.mae);
    case "why_in": return x.entry_reason ?? "";
    case "exit": return exitKind(x.exit_reason);
    default: return null;
  }
}

export type Op = ">" | "<" | "=" | "!=" | "has";
/** A condition: column, operation, value as typed (number, date «2026-11-28» / «28.11.2026», or text). */
export interface DealCond { k: string; op: Op; v: string }

/** A typed date → start of that local day (ms), or null. */
export function parseDay(s: string): number | null {
  const t = s.trim();
  let m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(t);
  if (m) return new Date(+m[1], +m[2] - 1, +m[3]).getTime();
  m = /^(\d{1,2})\.(\d{1,2})\.(\d{4})$/.exec(t);
  if (m) return new Date(+m[3], +m[2] - 1, +m[1]).getTime();
  return null;
}

/** A typed number: «1,5», «-2», «1k», «2m». */
export function parseNum(s: string): number {
  const t = s.trim().replace(/\s/g, "").replace(",", ".").toLowerCase();
  const m = /^(-?\d*\.?\d+)([km]?)$/.exec(t);
  if (!m) return NaN;
  return +m[1] * (m[2] === "k" ? 1e3 : m[2] === "m" ? 1e6 : 1);
}

/** Does the trade pass one condition? An empty value passes; an unknown number fails. */
export function passOne(x: ReportTrade, c: DealCond, names: Names): boolean {
  if (c.v.trim() === "") return true;
  const v = dealValue(x, c.k, names);
  if (DATE_COLS.has(c.k)) {
    const day = parseDay(c.v);
    if (day === null || typeof v !== "number") return false;
    const next = day + 86_400_000;
    return c.op === ">" ? v >= next : c.op === "<" ? v < day : c.op === "=" ? v >= day && v < next : c.op === "!=" ? v < day || v >= next : false;
  }
  if (TEXT_COLS.has(c.k) || c.op === "has") {
    const a = String(v ?? "").toLowerCase(), b = c.v.trim().toLowerCase();
    return c.op === "=" ? a === b : c.op === "!=" ? a !== b : a.includes(b);
  }
  const want = parseNum(c.v);
  if (typeof v !== "number" || !Number.isFinite(want)) return false;
  return c.op === ">" ? v > want : c.op === "<" ? v < want : c.op === "=" ? Math.abs(v - want) < 1e-9 : c.op === "!=" ? Math.abs(v - want) >= 1e-9 : false;
}

export const passAll = (x: ReportTrade, conds: DealCond[], names: Names) => conds.every((c) => passOne(x, c, names));

/** Sorted copy: numbers by value, text alphabetically; unknown values always last. */
export function sortDeals(list: ReportTrade[], k: string, dir: "asc" | "desc", names: Names, locale = "ru"): ReportTrade[] {
  const s = dir === "asc" ? 1 : -1;
  return list.slice().sort((a, b) => {
    const x = dealValue(a, k, names), y = dealValue(b, k, names);
    const ex = x === null || x === "", ey = y === null || y === "";
    if (ex || ey) return ex === ey ? b.closed - a.closed : ex ? 1 : -1;
    const r = typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), locale);
    return r === 0 ? b.closed - a.closed : r * s;
  });
}

/** Totals of a list: trades, winners %, net, average, best, worst, profit factor. */
export function dealStats(list: ReportTrade[]) {
  let net = 0, wins = 0, gw = 0, gl = 0, best = -Infinity, worst = Infinity, n = 0;
  for (const x of list) {
    const v = +x.pnl;
    if (!Number.isFinite(v)) continue;
    n++; net += v; if (v > 0) { wins++; gw += v; } else gl -= v;
    best = Math.max(best, v); worst = Math.min(worst, v);
  }
  return { n, winRate: n ? (wins / n) * 100 : 0, net, avg: n ? net / n : 0, best: n ? best : 0, worst: n ? worst : 0, pf: gl > 0 ? gw / gl : null };
}
