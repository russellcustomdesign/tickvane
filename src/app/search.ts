// Pure helpers for instrument search and price steps (unit-tested in test/ui-logic.test.ts).
import { Decimal } from "../blocks/domain-types/index.ts";
import type { ProductRow } from "./feed.ts";

export function filterProducts(all: ProductRow[], query: string, favorites: string[], onlyFavorites: boolean, limit = 200): ProductRow[] {
  const q = query.trim().toUpperCase().replace(/[\s/]+/g, "-");
  const fav = new Set(favorites);
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const match = (p: ProductRow) => {
    if (onlyFavorites && !fav.has(p.id)) return false;
    if (!q) return true;
    if (p.id.includes(q) || p.base.toUpperCase().startsWith(q)) return true;
    const name = p.name.toLowerCase();
    return words.length > 0 && words.every((w) => name.includes(w));
  };
  const rank = (p: ProductRow) => (fav.has(p.id) ? 0 : 1) * 10 + (q && (p.base.toUpperCase() === q || p.id === q) ? 0 : 1) * 2 + (p.disabled ? 5 : 0);
  // stable: keep venue order (volume) inside each rank
  return all.map((p, i) => ({ p, i })).filter(({ p }) => match(p)).sort((a, b) => rank(a.p) - rank(b.p) || a.i - b.i).slice(0, limit).map(({ p }) => p);
}

/** Grouping steps for the order book: the tick size × 10, × 100, × 1000, × 10000 (raw levels first). */
export function priceSteps(quoteInc: string | null | undefined): string[] {
  if (!quoteInc) return [];
  let inc: Decimal;
  try { inc = Decimal.parse(quoteInc).normalize(); } catch { return []; }
  if (inc.isNegative || inc.isZero) return [];
  const ten = Decimal.parse("10");
  const out: string[] = [];
  // a step that is not a power of ten (futures: BTC perp moves in 5 USD): 2×, 5×, 10×, 20× of it
  const digits = inc.toString().replace(/[-.]/g, "").replace(/^0+/, "");
  if (digits !== "1") {
    for (const k of ["2", "5", "10", "20"]) out.push(inc.mul(Decimal.parse(k)).normalize().toString());
    return out;
  }
  let s = inc;
  for (let i = 0; i < 4; i++) { s = s.mul(ten).normalize(); out.push(s.toString()); }
  return out;
}

export function toggleFavorite(list: string[], id: string): string[] {
  return list.includes(id) ? list.filter((x) => x !== id) : [...list, id];
}

/** "9.43" (percent) → "0.0943" (ratio) exactly; null when not a number. */
export function pctToRatio(pct: string | null): string | null {
  if (pct === null) return null;
  try {
    const d = Decimal.parse(pct.trim());
    return d.div(Decimal.parse("100"), Math.min(18, d.scale + 2), "HalfEven").toString();
  } catch { return null; }
}

export type SortKey = "volume" | "price" | "change";
export type SortDir = "desc" | "asc";

/** Rate to USD for each quote currency, from the venue's own pairs (USD/USDC/USDT = 1; EUR via USDC-EUR, BTC via BTC-USD…). */
export function usdRates(all: ProductRow[]): Map<string, number> {
  const rates = new Map<string, number>([["USD", 1], ["USDC", 1], ["USDT", 1]]);
  const px = new Map(all.filter((p) => p.price !== null).map((p) => [p.id, +p.price!])); // display/sort only
  for (const p of all) {
    const q = p.quote;
    if (rates.has(q)) continue;
    for (const usd of ["USD", "USDC", "USDT"]) {
      const direct = px.get(`${q}-${usd}`);
      if (direct && direct > 0) { rates.set(q, direct); break; }
      const inverse = px.get(`${usd}-${q}`);
      if (inverse && inverse > 0) { rates.set(q, 1 / inverse); break; }
    }
  }
  return rates;
}

/** 24h traded value in USD (price × base volume × quote rate); null when unknown. */
export function usdVolume(p: ProductRow, rates: Map<string, number>): number | null {
  const r = rates.get(p.quote);
  if (r === undefined || p.price === null || p.volume === null) return null;
  // futures volume counts contracts
  return +p.price * +p.volume * r * (p.contract_size ? +p.contract_size : 1);
}

/** Sort rows by 24h USD volume, USD price or 24h change. Rows without a value and disabled rows go last. */
export function sortProducts(rows: ProductRow[], key: SortKey, dir: SortDir, rates: Map<string, number>): ProductRow[] {
  const val = (p: ProductRow): number | null => {
    if (p.disabled) return null;
    if (key === "volume") return usdVolume(p, rates);
    if (key === "change") return p.change_pct === null ? null : +p.change_pct;
    const r = rates.get(p.quote);
    return p.price === null || r === undefined ? null : +p.price * r;
  };
  const sign = dir === "desc" ? -1 : 1;
  return rows.map((p, i) => ({ p, i, v: val(p) })).sort((a, b) => {
    if (a.v === null || Number.isNaN(a.v)) return b.v === null || Number.isNaN(b.v) ? a.i - b.i : 1;
    if (b.v === null || Number.isNaN(b.v)) return -1;
    return sign * (a.v - b.v) || a.i - b.i;
  }).map(({ p }) => p);
}

/** Header click cycle: off → desc → asc → off. */
export function nextSort(cur: { key: SortKey; dir: SortDir } | null, key: SortKey): { key: SortKey; dir: SortDir } | null {
  if (!cur || cur.key !== key) return { key, dir: "desc" };
  return cur.dir === "desc" ? { key, dir: "asc" } : null;
}
