// Book metrics of the open pair (owner 2026-11-24): liquidity depth within ±0.5 % / ±1 % of the mid, slippage of
// our order size, and what walls do over time — pulled before the price comes (spoofing), eaten by trades, or
// refilled while trades keep hitting them (icebergs). Pure: the order book panel feeds it the book (the ±1.5 %
// depth grid when the tick chart sends it, else the visible levels) and the new ticks.
import type { WireTick } from "./tape.ts";

/** [price, size] (size in base units; futures: contracts, × `mult` for base units) */
export type Lvl = [number, number];

export interface Depth { bid05: number; ask05: number; bid1: number; ask1: number }

/** Quote value of the book within ±0.5 % and ±1 % of the mid. */
export function depth(bids: Lvl[], asks: Lvl[], mid: number, mult = 1): Depth {
  const sum = (ls: Lvl[], pct: number, side: 1 | -1) => ls.filter(([p]) => side > 0 ? p <= mid * (1 + pct / 100) : p >= mid * (1 - pct / 100)).reduce((a, [p, s]) => a + p * s * mult, 0);
  return { bid05: sum(bids, 0.5, -1), ask05: sum(asks, 0.5, 1), bid1: sum(bids, 1, -1), ask1: sum(asks, 1, 1) };
}

/** Slippage of a market order of `quote` money against the levels (best first), % from the best price; null when the
 * book shown is too thin for it. */
export function slippage(levels: Lvl[], quote: number, mult = 1): number | null {
  if (!(quote > 0) || levels.length === 0) return null;
  const best = levels[0][0];
  let left = quote, base = 0;
  for (const [p, s] of levels) {
    const take = Math.min(left, p * s * mult);
    base += take / p;
    left -= take;
    if (left <= 1e-9) break;
  }
  if (left > 1e-9 || base <= 0) return null;
  return Math.abs(quote / base / best - 1) * 100;
}

export interface WallEvent { at: number; kind: "pulled" | "eaten" | "iceberg"; side: "bid" | "ask"; price: number; value: number; ratio?: number }

interface Wall { side: "bid" | "ask"; price: number; first: number; max: number; traded: number }

/** Walls: levels of at least 5 × the median level value (and 1 000 quote) within the depth shown. */
export class BookWatch {
  walls = new Map<string, Wall>();
  traded = new Map<string, number>();
  events: WallEvent[] = [];
  lastIdx = -1;
  step = 0;
  /** price → the level key (grouped like the book) */
  key(side: "bid" | "ask", p: number) { const g = this.step > 0 ? Math.round(p / this.step) * this.step : p; return `${side}:${+g.toFixed(10)}`; }

  update(bids: Lvl[], asks: Lvl[], mid: number, ticks: WireTick[], now: number, mult = 1, step = 0) {
    if (!(mid > 0)) return;
    if (step !== this.step) { this.walls.clear(); this.traded.clear(); this.step = step; }
    // new trades: a buy hits the asks, a sell the bids
    for (const t of ticks) {
      if (t[0] <= this.lastIdx) continue;
      this.lastIdx = t[0];
      const side = t[4] === "b" ? "ask" : t[4] === "s" ? "bid" : null;
      if (!side) continue;
      const k = this.key(side, +t[2]);
      this.traded.set(k, (this.traded.get(k) ?? 0) + +t[3] * mult * +t[2]);
    }
    const vals = [...bids, ...asks].map(([p, s]) => p * s * mult).sort((a, b) => a - b);
    const med = vals[vals.length >> 1] ?? 0;
    const bigFrom = Math.max(med * 5, 1_000);
    const seen = new Set<string>();
    const look = (ls: Lvl[], side: "bid" | "ask") => {
      for (const [p, s] of ls) {
        const v = p * s * mult;
        const k = this.key(side, p);
        const w = this.walls.get(k);
        if (w) {
          seen.add(k);
          w.max = Math.max(w.max, v);
          w.traded = this.traded.get(k) ?? 0;
          // an iceberg: trades at the level are already 2 × the most it ever showed, and it is still there
          if (w.traded >= w.max * 2 && !this.events.some((e) => e.kind === "iceberg" && e.price === p && now - e.at < 60_000)) this.push({ at: now, kind: "iceberg", side, price: p, value: w.max, ratio: w.traded / w.max });
        } else if (v >= bigFrom) {
          seen.add(k);
          this.walls.set(k, { side, price: p, first: now, max: v, traded: this.traded.get(k) ?? 0 });
        }
      }
    };
    look(bids, "bid"); look(asks, "ask");
    for (const [k, w] of this.walls) {
      if (seen.has(k)) continue;
      this.walls.delete(k);
      // gone: the price was near (0.3 %) and trades took less than half of it → pulled before the touch (spoofing);
      // trades took half or more → eaten; far from the price → just moved, not an event
      const near = Math.abs(w.price / mid - 1) * 100 <= 0.3;
      const tradedNow = this.traded.get(k) ?? 0;
      if (now - w.first < 2_000) continue;
      if (tradedNow >= w.max * 0.5) this.push({ at: now, kind: "eaten", side: w.side, price: w.price, value: w.max });
      else if (near) this.push({ at: now, kind: "pulled", side: w.side, price: w.price, value: w.max });
    }
    // levels far from the price forget their trades
    for (const k of this.traded.keys()) { const p = +k.split(":")[1]; if (Math.abs(p / mid - 1) > 0.03) this.traded.delete(k); }
  }
  private push(e: WallEvent) { this.events = [e, ...this.events].slice(0, 8); }
}
