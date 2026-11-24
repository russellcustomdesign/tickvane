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
export interface ScanTable { quote: string; total: number; done: number; live: boolean; now: number; error: string; rows: ScanRow[] }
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
