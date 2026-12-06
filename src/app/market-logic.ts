// Market analysis table (pure): row types from the app (src-tauri/src/scanner.rs), sorting, number and trend labels.
export interface ScanTrend { a: number; d: -1 | 0 | 1; c: number; w: number }
export interface ScanRow {
  id: string; price: number; chg: number; vol24: number; vol4h: number; vol5m: number; vol1m: number;
  /** largest [buy, sell] trade in quote over 1 min, 15 min, 1 h, 4 h */
  max: [number, number][];
  /** minutes of trades seen for the largest-trade columns */
  span: number;
  /** trends on 1m, 5m, 15m, 1h, 4h, 1d (null = not enough candles yet) */
  trends: (ScanTrend | null)[];
  at: number;
  /** futures: what one contract costs now (contract size × price) */
  cv?: number | null;
  /** Kraken: highest margin leverage of the pair (null: no margin) */
  lev?: number | null;
  /** extra metrics in EXT_FIELDS order (null = not known yet) */
  x?: (number | null)[];
}
/** done = pairs whose history is loaded; live = the trade stream is connected */
export interface ScanTable { breadth?: number | null; quote: string; total: number; done: number; live: boolean; now: number; error: string; rows: ScanRow[];
  /** saved filters and the pairs passing each now (by filter id) */
  filters?: ScanFilter[]; pass?: Record<string, string[]> }
/** A filter: every condition must hold; f = field (FILTER_FIELDS), op ">" | "<", v = number. */
export interface ScanCond { f: string; op: ">" | "<"; v: number }
/** market: "spot" (pairs of the spot quote the table loads, USD by default) or "futures" (US futures, …-CDE). */
export interface ScanFilter { id: string; name: string; alerts: boolean; market?: "spot" | "futures"; conds: ScanCond[] }
/** What the table shows: spot pairs to USD or USDC, or US futures. */
/** «MARGIN»: Kraken spot USD pairs that can be traded on margin. */
export type ScanMarket = "USD" | "USDC" | "FUT" | "MARGIN" | "PERP" | "KFUT";
/** A futures view: Coinbase «Фьючерсы» (FUT), Kraken «Перпы» (PERP, PF_) and «Фьючерсы» (KFUT, FF_). */
export const isFutView = (q: ScanMarket) => q === "FUT" || q === "PERP" || q === "KFUT";
/** The table to show for a filter: futures → FUT; spot → the current spot quote (USD if the table shows futures). */
export function marketFor(f: ScanFilter, view: ScanMarket): ScanMarket { return f.market === "futures" ? (isFutView(view) ? view : "FUT") : isFutView(view) ? "USD" : view; }

/** Fields a condition can test (same as strategy_core::scan::FIELDS), grouped for the picker. Volumes and largest
 * trades are in the quote currency; tr* are trend angles in degrees (above 10 long, below −10 short). */
export const FILTER_FIELDS = ["vol24", "vol4h", "vol5m", "vol1m", "chg24", "price",
  "buy1m", "sell1m", "buy15m", "sell15m", "buy1h", "sell1h", "buy4h", "sell4h",
  "tr1m", "tr5m", "tr15m", "tr1h", "tr4h", "tr1d"] as const;

/** Extra metrics (same order as strategy_core::scan::EXT_FIELDS): order flow, volatility and levels, link to the
 * market, futures. Units: chg*, bsh*, abs5m, whl5m, spr, atr5m, rv1h, vwap, poc, rs1h, brd1h, fund, basis, oi1h — %;
 * dlt*, oi — quote currency; tps1m — trades per second; sprx, sqz, beta1h — ratios; corr1h — −1…1. */
export const EXT_FIELDS = ["chg1m", "chg5m", "chg1h", "dlt1m", "dlt5m", "dlt1h", "dlt4h", "bsh1m", "bsh5m", "abs5m",
  "whl5m", "tps1m", "spr", "sprx", "atr5m", "rv1h", "sqz", "vwap", "poc", "corr1h", "beta1h", "rs1h", "brd1h",
  "fund", "basis", "oi", "oi1h", "dep05b", "dep05a", "bimb1",
  "zsup", "zres", "zsups", "zress", "zin", "pfig", "pbrk", "pcnt", "btc1h", "btc4h", "bsh1h", "cdiv1h"] as const;
/** Pattern fields (owner 2026-11-28): zones and figures from every pair's 15m / 1h / 4h candles. zsup, zres — %;
 * zsups, zress, zin — zone score 0–100; pfig, pbrk — ±score; pcnt — a count. */
export const PAT_FIELDS: readonly ExtField[] = ["zsup", "zsups", "zres", "zress", "zin", "pfig", "pbrk", "pcnt"];
export type ExtField = typeof EXT_FIELDS[number];
/** Column groups of the table (beyond pair, price, 24 h change and 24 h volume). */
export const COL_GROUPS: Record<string, readonly ExtField[]> = {
  flow: ["dlt1m", "dlt5m", "dlt1h", "dlt4h", "bsh1m", "bsh5m", "bsh1h", "cdiv1h", "abs5m", "whl5m", "tps1m"],
  vol: ["chg1m", "chg5m", "chg1h", "spr", "sprx", "atr5m", "rv1h", "sqz", "vwap", "poc"],
  link: ["corr1h", "beta1h", "rs1h", "chg1h", "brd1h", "btc1h", "btc4h"],
  fut: ["fund", "basis", "oi", "oi1h", "dlt5m", "bsh5m"],
  book: ["spr", "dep05b", "dep05a", "bimb1", "bsh5m", "abs5m"],
  pat: ["zsup", "zsups", "zres", "zress", "zin", "pfig", "pbrk", "pcnt", "vwap", "poc"],
};
/** Every field a filter can test. */
export const ALL_FILTER_FIELDS: readonly string[] = [...FILTER_FIELDS, ...EXT_FIELDS];
/** The locale key of a field's detailed hint (base fields share the column hints). */
export function hintKey(f: string): string {
  if (f === "vol24" || f === "vol4h") return "scan.h.vol24";
  if (f === "vol5m" || f === "vol1m") return "scan.h.vol5m";
  if (/^(buy|sell)\d/.test(f)) return "scan.max_hint";
  if (/^tr\d/.test(f)) return "scan.trend_col_hint";
  return `scan.h.${f}`;
}
/** How an extra value is shown: money compact, % with 2 digits, ratios with 2. */
export function extText(f: string, v: number | null | undefined, locale = "en-US"): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return "—";
  if (f === "dep05b" || f === "dep05a") return compact(v, locale);
  if (f.startsWith("dlt") || f === "oi") return (v > 0 ? "+" : "") + compact(v, locale);
  if (f === "tps1m") return v.toFixed(1);
  if (f === "zsups" || f === "zress" || f === "zin" || f === "pcnt") return String(Math.round(v));
  if (f === "pfig" || f === "pbrk") return `${v > 0 ? "+" : ""}${Math.round(v)}`;
  if (f === "corr1h" || f === "beta1h" || f === "sprx" || f === "sqz") return v.toFixed(2);
  if (f === "fund") return `${v.toFixed(4)}%`;
  if (f === "spr") return `${v.toFixed(3)}%`;
  return `${v > 0 && !["bsh1m", "bsh5m", "whl5m", "brd1h", "atr5m", "rv1h", "zsup", "zres"].includes(f) ? "+" : ""}${v.toFixed(2)}%`;
}

/** "5m" / "5M" → 5 000 000, "50k" → 50 000, "1.5b" → 1.5e9, "-30" → −30; NaN when it is not a number. */
export function parseAmount(s: string): number {
  const m = /^\s*(-?[\d.,]+)\s*([kmbкмб]?)\s*$/i.exec(s);
  if (!m) return NaN;
  const v = +m[1].replace(",", ".");
  const k = m[2].toLowerCase();
  return v * (k === "k" || k === "к" ? 1e3 : k === "m" || k === "м" ? 1e6 : k === "b" || k === "б" ? 1e9 : 1);
}

/** A new filter id (short, unique among `taken`). */
export function newFilterId(taken: string[]): string {
  for (let i = 1; ; i++) { const id = `f${i}`; if (!taken.includes(id)) return id; }
}

/** Rows of the table that pass the chosen filter (all rows when none is chosen). */
export function passRows(rows: ScanRow[], filterId: string, pass: Record<string, string[]> | undefined): ScanRow[] {
  if (!filterId) return rows;
  const ok = new Set(pass?.[filterId] ?? []);
  return rows.filter((r) => ok.has(r.id));
}
export interface ScanSort { key: string; dir: "asc" | "desc" }

/** 1 234 → 1.2k, 4 500 000 → 4.5m, 2.1e9 → 2.1b. */
export function compact(x: number, locale = "en-US"): string {
  const a = Math.abs(x);
  const f = (v: number, s: string) => `${v.toLocaleString(locale, { maximumFractionDigits: v >= 100 ? 0 : 1 })}${s}`;
  if (a >= 1e9) return f(x / 1e9, "b");
  if (a >= 1e6) return f(x / 1e6, "m");
  if (a >= 1e3) return f(x / 1e3, "k");
  return x.toLocaleString(locale, { maximumFractionDigits: 0 });
}

type T = (k: string, v?: Record<string, string | number>) => string;
/** "short | −49°" */
export function trendLabel(x: ScanTrend, t: T): string {
  return `${t(x.d > 0 ? "scan.long" : x.d < 0 ? "scan.short" : "scan.flat")} | ${Math.round(x.a)}°`;
}

/** Value used for sorting by a column key. */
function sortValue(r: ScanRow, key: string): number | string {
  if (key === "id") return r.id;
  const m = /^max(\d)$/.exec(key);
  if (m) { const v = r.max[+m[1]]; return v ? Math.max(v[0], v[1]) : 0; }
  const tr = /^trend(\d)$/.exec(key);
  if (tr) return r.trends[+tr[1]]?.a ?? -1000;
  const xi = (EXT_FIELDS as readonly string[]).indexOf(key);
  if (xi >= 0) return r.x?.[xi] ?? -1e18;
  return (r as unknown as Record<string, number>)[key] ?? 0;
}

export function sortRows(rows: ScanRow[], s: ScanSort): ScanRow[] {
  const k = s.dir === "asc" ? 1 : -1;
  return rows.slice().sort((a, b) => {
    const x = sortValue(a, s.key), y = sortValue(b, s.key);
    return (typeof x === "string" ? x.localeCompare(String(y)) : x - (y as number)) * k;
  });
}
