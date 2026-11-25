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
}
/** done = pairs whose history is loaded; live = the trade stream is connected */
export interface ScanTable { quote: string; total: number; done: number; live: boolean; now: number; error: string; rows: ScanRow[];
  /** saved filters and the pairs passing each now (by filter id) */
  filters?: ScanFilter[]; pass?: Record<string, string[]> }
/** A filter: every condition must hold; f = field (FILTER_FIELDS), op ">" | "<", v = number. */
export interface ScanCond { f: string; op: ">" | "<"; v: number }
export interface ScanFilter { id: string; name: string; alerts: boolean; conds: ScanCond[] }

/** Fields a condition can test (same as strategy_core::scan::FIELDS), grouped for the picker. Volumes and largest
 * trades are in the quote currency; tr* are trend angles in degrees (above 10 long, below −10 short). */
export const FILTER_FIELDS = ["vol24", "vol4h", "vol5m", "vol1m", "chg24", "price",
  "buy1m", "sell1m", "buy15m", "sell15m", "buy1h", "sell1h", "buy4h", "sell4h",
  "tr1m", "tr5m", "tr15m", "tr1h", "tr4h", "tr1d"] as const;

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
  return (r as unknown as Record<string, number>)[key] ?? 0;
}

export function sortRows(rows: ScanRow[], s: ScanSort): ScanRow[] {
  const k = s.dir === "asc" ? 1 : -1;
  return rows.slice().sort((a, b) => {
    const x = sortValue(a, s.key), y = sortValue(b, s.key);
    return (typeof x === "string" ? x.localeCompare(String(y)) : x - (y as number)) * k;
  });
}
