// Subscribes to the Rust market feed (Tauri events) and keeps UI-ready state.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type WireLevel = [price: string, size: string, cumulative: string];
import { ascending, mergeFullTicks, mergeTail, mergeTicks, type WireCandle } from "./candles.ts";
import type { WireTick } from "./tape.ts";
export type { WireCandle } from "./candles.ts";
export type WireTrade = [id: string, tsMs: number, price: string, size: string, side: "buy" | "sell" | null];

export interface WireSnapshot {
  v: 1;
  /** data run of the window (changes on a new feed, replay start, replay rewind) and whether it is a replay */
  epoch?: number;
  replay?: boolean;
  instrument: string;
  source: string;
  integrity: string;
  freshness: { state: "no_data" | "fresh" | "stale"; age_ms?: number };
  latency_ms: number | null;
  gaps: number;
  reconnects: number;
  book: { bids: WireLevel[]; asks: WireLevel[]; spread: string | null; mid: string | null; imbalance: string | null };
  candles: WireCandle[];
  candles_full: boolean;
  trades: WireTrade[];
  /** "candles" (1m) | "candles:<seconds>" (5m … 24h) | "ticks" (absent in older backends = candles) */
  chart_mode?: string;
  /** n_trades: [bar id, first trade time ms] */
  bar_times?: [number, number][];
  /** ticks: [trade index, time ms, price, size, aggressor "b" | "s" | ""] */
  ticks?: WireTick[];
  /** ticks mode, about 3 times a second: whole book ±1.5 % around mid, grouped with `step` */
  depth?: { step: string; bids: [string, string][]; asks: [string, string][] };
  /** ticks: [venue side equal to side inferred from the book, compared] (ASSUMPTIONS #9 live check) */
  side_check?: [number, number];
  /** ticks: history put in front of the live trades: [from own recordings, from the venue, still loading] */
  tick_hist?: [number, number, boolean];
}

export interface ConnStatus { state: string; detail: string; tsMs: number }

export interface FeedState {
  snapshot: WireSnapshot | null;
  /** All candles, oldest first (merged from full refreshes and tails). */
  candles: WireCandle[];
  /** Increments when the whole candle list was replaced (chart calls setData). */
  candlesVersion: number;
  status: Record<string, ConnStatus>;
  /** Chart mode of `candles` / `ticks` below. */
  mode: string;
  /** ticks mode: oldest first */
  ticks: WireTick[];
  /** n_trades mode: bar id → first trade time (ms) */
  barTimes: Map<number, number>;
  /** latest deep book (ticks mode) */
  depth: WireSnapshot["depth"] | null;
}


export function useMarketFeed(product: string | null): FeedState {
  const empty = (): FeedState => ({ snapshot: null, candles: [], candlesVersion: 0, status: {}, mode: "candles", ticks: [], barTimes: new Map(), depth: null });
  const [state, setState] = useState<FeedState>(empty);
  const candlesRef = useRef<WireCandle[]>([]);
  const ticksRef = useRef<WireTick[]>([]);
  const timesRef = useRef<Map<number, number>>(new Map());
  const modeRef = useRef("candles");
  const epochRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    if (!product) return;
    let cancelled = false;
    const unlisten: UnlistenFn[] = [];
    candlesRef.current = []; ticksRef.current = []; timesRef.current = new Map(); modeRef.current = "candles"; epochRef.current = undefined;
    setState(empty());

    (async () => {
      unlisten.push(await listen<string>("market://snapshot", (e) => {
        if (cancelled) return;
        let s: WireSnapshot;
        try { s = JSON.parse(e.payload) as WireSnapshot; } catch { return; }
        if (!s.instrument.endsWith(":" + product)) return;
        if (s.epoch !== undefined && s.epoch !== epochRef.current) {
          // live ↔ replay or a rewind: the old series does not belong to the new run
          epochRef.current = s.epoch;
          candlesRef.current = []; ticksRef.current = []; timesRef.current = new Map();
        }
        const full = s.candles_full;
        const mode = s.chart_mode ?? "candles";
        if (mode !== modeRef.current && !full) {
          // a tail of another chart mode: keep the book/trades, wait for the full series of the new mode
          setState((prev) => ({ ...prev, snapshot: s }));
          return;
        }
        modeRef.current = mode;
        candlesRef.current = ascending(full ? s.candles : mergeTail(candlesRef.current, s.candles));
        if (s.ticks) ticksRef.current = full ? mergeFullTicks(ticksRef.current, s.ticks) : mergeTicks(ticksRef.current, s.ticks);
        if (s.bar_times) {
          const m = full ? new Map<number, number>() : new Map(timesRef.current);
          for (const [id, ms] of s.bar_times) m.set(id, ms);
          timesRef.current = m;
        }
        setState((prev) => ({ ...prev, snapshot: s, mode, depth: s.depth ?? (mode === "ticks" ? prev.depth : null), candles: candlesRef.current, ticks: ticksRef.current, barTimes: timesRef.current, candlesVersion: full ? prev.candlesVersion + 1 : prev.candlesVersion }));
      }));
      unlisten.push(await listen<string>("market://status", (e) => {
        if (cancelled) return;
        try {
          const p = JSON.parse(e.payload) as { conn: string; state: string; detail: string; ts_ms: number };
          setState((prev) => ({ ...prev, status: { ...prev.status, [p.conn]: { state: p.state, detail: p.detail, tsMs: p.ts_ms } } }));
        } catch { /* ignore malformed */ }
      }));
      if (!cancelled) await invoke("start_feed", { product });
    })().catch((err) => {
      setState((prev) => ({ ...prev, status: { ...prev.status, app: { state: "error", detail: String(err), tsMs: Date.now() } } }));
    });

    return () => {
      cancelled = true;
      unlisten.forEach((u) => u());
      invoke("stop_feed").catch(() => undefined);
    };
  }, [product]);

  return state;
}

export interface VenueCard { id: string; name: string; kind: "cex" | "dex"; state: string; markets: string[] }

export async function loadVenues(): Promise<VenueCard[]> {
  const raw = await invoke<string>("venues");
  return JSON.parse(raw) as VenueCard[];
}

export interface ProductRow {
  id: string; base: string; quote: string; name: string; status: string; disabled: boolean;
  price: string | null; change_pct: string | null; volume: string | null; quote_inc: string | null; base_inc: string | null;
  /** "spot" or "futures" (US perpetual-style futures); futures: base units per contract, last funding rate */
  market?: Market; contract_size?: string | null; funding_rate?: string | null;
  /** futures: highest leverage the venue allows (null when the product does not say) */
  max_lev?: number | null;
}
/** "margin": Kraken spot pairs with leverage (demo only, owner 2026-12-05). */
export type Market = "spot" | "futures" | "margin";
/** Coinbase US futures ids end with -CDE (Coinbase Derivatives Exchange), e.g. BIP-20DEC30-CDE; Kraken futures are
 *  PF_ (perpetuals) and FF_ (dated) symbols, e.g. PF_XBTUSD, FF_ETHUSD_251226 (owner 2026-12-05). */
export const isFutures = (id: string) => id.endsWith("-CDE") || /^(PF|FF|PI|FI)_/.test(id);
/** A Kraken perpetual (PF_ / PI_)? */
export const isKrPerp = (id: string) => /^(PF|PI)_/.test(id);

const productsCache: Partial<Record<Market, Promise<ProductRow[]>>> = {};
/** Futures ids → their coin (filled when the futures list loads), for short labels like "BTC PERP". */
const futBase = new Map<string, string>();

/** A short label for a pair: spot ids as they are, futures as "<coin> PERP". */
export function pairLabel(id: string): string {
  if (!isFutures(id)) return id;
  const kr = /^(PF|FF|PI|FI)_([A-Z0-9]+?)(USD)(?:_(\d{6}))?$/.exec(id);
  if (kr) {
    const coin = futBase.get(id) ?? (kr[2] === "XBT" ? "BTC" : kr[2] === "XDG" ? "DOGE" : kr[2]);
    return kr[4] ? `${coin} ${kr[4].slice(4, 6)}.${kr[4].slice(2, 4)}.${kr[4].slice(0, 2)}` : `${coin} PERP`;
  }
  const b = futBase.get(id);
  return b ? `${b} PERP` : id.replace(/-\d+[A-Z]{3}\d+-CDE$/, "") + " PERP";
}

/** Product list of a market from the venue (cached for the session; retried after a failure). */
export function loadProducts(market: Market = "spot"): Promise<ProductRow[]> {
  let p = productsCache[market];
  if (!p) {
    p = invoke<string>("products", { market }).then((raw) => {
      const rows = JSON.parse(raw) as ProductRow[];
      for (const r of rows) if (isFutures(r.id)) futBase.set(r.id, r.base);
      return rows;
    });
    productsCache[market] = p;
    p.catch(() => { delete productsCache[market]; });
  }
  return p;
}

export function useProducts(market: Market = "spot"): { products: ProductRow[] | null; error: string | null } {
  const [products, setProducts] = useState<ProductRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    setProducts(null); setError(null);
    loadProducts(market).then((p) => { if (alive) setProducts(p); }).catch((e) => { if (alive) setError(String(e)); });
    return () => { alive = false; };
  }, [market]);
  return { products, error };
}

export async function setBookStep(step: string): Promise<void> {
  await invoke("set_book_step", { step });
}

export async function setChartMode(mode: string): Promise<void> {
  await invoke("set_chart_mode", { mode });
}
