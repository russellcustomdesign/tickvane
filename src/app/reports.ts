// Demo trading report (pure): per pair and per quote currency, from fills and positions.
import type { DemoState } from "./demo.ts";

export interface ReportRow { product: string; quote: string; fills: number; buys: number; sells: number; bought: number; sold: number; fees: number; realized: number }

export function tradingReport(s: DemoState | null, sinceMs = 0): { rows: ReportRow[]; totals: Record<string, { fees: number; realized: number; fills: number }> } {
  const rows = new Map<string, ReportRow>();
  const get = (product: string) => {
    let r = rows.get(product);
    if (!r) { r = { product, quote: product.split("-")[1] ?? "", fills: 0, buys: 0, sells: 0, bought: 0, sold: 0, fees: 0, realized: 0 }; rows.set(product, r); }
    return r;
  };
  for (const f of s?.fills ?? []) {
    if (f.ts < sinceMs) continue;
    const r = get(f.product), n = +f.price * +f.size; // display totals only
    r.fills += 1; r.fees += +f.fee;
    if (f.side === "buy") { r.buys += 1; r.bought += n; } else { r.sells += 1; r.sold += n; }
  }
  // realized P&L is kept per pair by the engine (all time)
  if (sinceMs === 0) for (const p of s?.positions ?? []) get(p.product).realized = +p.realized;
  const totals: Record<string, { fees: number; realized: number; fills: number }> = {};
  for (const r of rows.values()) {
    const t = (totals[r.quote] ??= { fees: 0, realized: 0, fills: 0 });
    t.fees += r.fees; t.realized += r.realized; t.fills += r.fills;
  }
  return { rows: [...rows.values()].sort((a, b) => b.fills - a.fills), totals };
}
