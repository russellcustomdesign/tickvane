// Simulation chart helpers (pure): markers for where a strategy would have bought and sold.
import type { BacktestTrade } from "./strategy-logic.ts";
export interface SimLabels { buy: string; tp: string; sl: string; exit: string }

/** Bar start (s) that contains `ms`, so a marker sits on an existing bar. */
export function barAt(starts: number[], ms: number): number | null {
  const s = Math.floor(ms / 1000);
  let lo = 0, hi = starts.length - 1, best = -1;
  while (lo <= hi) { const m = (lo + hi) >> 1; if (starts[m] <= s) { best = m; lo = m + 1; } else hi = m - 1; }
  return best >= 0 ? starts[best] : null;
}

export function simMarkers(bars: [number, number, number, number, number][], trades: BacktestTrade[], labels: SimLabels, shift: number) {
  const starts = bars.map((b) => b[0]);
  const out: { time: number; position: "belowBar" | "aboveBar"; color: string; shape: "arrowUp" | "arrowDown"; text: string }[] = [];
  for (const x of trades) {
    const a = barAt(starts, x.opened);
    if (a !== null) out.push({ time: a + shift, position: "belowBar", color: "#2ebd85", shape: "arrowUp", text: labels.buy });
    const b = barAt(starts, x.closed);
    if (b !== null) out.push({ time: b + shift, position: "aboveBar", color: x.pnl >= 0 ? "#2ebd85" : "#e85454", shape: "arrowDown",
      text: x.reason === "tp" ? labels.tp : x.reason === "sl" ? labels.sl : labels.exit });
  }
  return out.sort((p, q) => p.time - q.time);
}

