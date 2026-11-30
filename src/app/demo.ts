// Demo trading client (block execution-engine, demo mode): talks to the Rust engine, polls its state.
import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

export interface DemoOrder {
  id: number; product: string; side: "buy" | "sell"; type: "market" | "limit"; price: string | null;
  size: string; filled: string; avg: string | null; fees: string; status: "open" | "filled" | "cancelled"; ts: number; source?: string;
}
export interface DemoFill { order_id: number; product: string; side: "buy" | "sell"; price: string; size: string; fee: string; liquidity: "maker" | "taker"; ts: number }
export interface DemoState {
  v: 1;
  start: { asset: string; amount: string };
  fees: { maker: string; taker: string };
  balances: { asset: string; total: string; available: string }[];
  positions: { product: string; qty: string; cost: string; realized: string }[];
  open: DemoOrder[]; closed: DemoOrder[]; fills: DemoFill[]; version: number;
  open_positions?: DemoPosition[];
  closed_positions?: DemoClosedPosition[];
  merge_positions?: boolean;
  log?: DemoLog[];
  /** last trade price per pair (also pairs watched in the background) */
  marks?: Record<string, string>;
  /** cloud orders: wait in the app, go to the book as a limit at `price` when the price reaches `trigger` */
  clouds?: CloudOrder[];
  /** most resting orders per pair in the book (venue limit with a margin) */
  venue_max_open?: number;
  /** USD held as margin by open futures positions */
  margin_used?: string;
  risk?: DemoRisk;
  realized_today?: string;
  loss_blocked?: boolean;
}
export interface DemoLog { ts: number; kind: string; product: string; detail: string }
export interface DemoRisk { max_order_quote: string | null; max_daily_loss: string | null; max_positions: number | null; dup_ms: number; day_offset_min: number }
export interface CloudOrder { id: number; product: string; side: "buy" | "sell"; price: string; trigger: string; back: string; size: string; source: string; created: number; expires: number | null; live: number | null; sent: number }
export interface CloudArgs { product: string; side: "buy" | "sell"; price: string; trigger: string; size: string; baseInc: string; quoteInc: string; tpPct?: string | null; slPct?: string | null; expiresMin?: number | null;
  /** a grid's tag "grid:<n>:<batch>" */
  reason?: string | null }
/** Futures positions also carry: short, lev, margin (USD held), contract (size of one contract), liq (liquidation price). */
export interface DemoPosition { id: number; product: string; qty: string; cost: string; entry: string | null; tp: string | null; sl: string | null; realized: string; opened: number; source?: string;
  short?: boolean; lev?: number; margin?: string; contract?: string; liq?: string | null }
export interface DemoClosedPosition { id: number; product: string; qty: string; entry: string; exit: string; realized: string; opened: number; closed: number; reason: string; source?: string; short?: boolean }
export interface PlaceArgs { product: string; side: "buy" | "sell"; kind: "market" | "limit"; price: string | null; size: string; baseInc: string; quoteInc: string; tpPct?: string | null; slPct?: string | null;
  /** futures: leverage and the size of one contract (size is then in contracts) */
  leverage?: number | null; contract?: string | null;
  /** a grid's tag "grid:<n>:<batch>" (its positions get their own stops, merging and trailing) */
  reason?: string | null }

const parse = (raw: string) => JSON.parse(raw) as DemoState;

export const demoApi = {
  state: () => invoke<string>("demo_state").then(parse),
  place: (a: PlaceArgs) => invoke<string>("demo_place", { ...a }).then(parse),
  cancel: (id: number) => invoke<string>("demo_cancel", { id }).then(parse),
  cancelAll: (product: string | null) => invoke<string>("demo_cancel_all", { product }).then(parse),
  reset: () => invoke<string>("demo_reset").then(parse),
  move: (id: number, price: string, baseInc: string, quoteInc: string) => invoke<string>("demo_move", { id, price, baseInc, quoteInc }).then(parse),
  closePosition: (id: number, baseInc: string, quoteInc: string) => invoke<string>("demo_close_position", { id, baseInc, quoteInc }).then(parse),
  /** price text, "" clears, undefined leaves as is */
  setTpSl: (id: number, tp?: string, sl?: string) => invoke<string>("demo_set_tpsl", { id, tp: tp ?? null, sl: sl ?? null }).then(parse),
  split: (id: number, parts: number, baseInc: string) => invoke<string>("demo_split", { id, parts, baseInc }).then(parse),
  merge: (ids: number[]) => invoke<string>("demo_merge", { ids }).then(parse),
  setRisk: (r: { maxOrder: string; maxLoss: string; maxPositions: number; dupMs: number; dayOffsetMin: number }) => invoke<string>("demo_set_risk", { ...r }).then(parse),
  setMerge: (on: boolean) => invoke<string>("demo_set_merge", { on }).then(parse),
  panic: (product: string, baseInc: string, quoteInc: string) => invoke<string>("demo_panic", { product, baseInc, quoteInc }).then(parse),
  cloudAdd: (a: CloudArgs) => invoke<string>("demo_cloud_add", { tpPct: null, slPct: null, expiresMin: null, reason: null, ...a }).then(parse),
  cloudCancel: (id: number) => invoke<string>("demo_cloud_cancel", { id }).then(parse),
};

/** Demo account, refreshed twice a second (resting orders fill from live trades). */
export function useDemo() {
  const [state, setState] = useState<DemoState | null>(null);
  const alive = useRef(true);
  const refresh = useCallback(() => { demoApi.state().then((s) => { if (alive.current) setState(s); }).catch(() => undefined); }, []);
  useEffect(() => {
    alive.current = true;
    refresh();
    const id = setInterval(refresh, 500);
    return () => { alive.current = false; clearInterval(id); };
  }, [refresh]);
  return { state, setState, refresh };
}

export function balanceOf(s: DemoState | null, asset: string): { total: string; available: string } {
  const b = s?.balances.find((x) => x.asset === asset);
  return { total: b?.total ?? "0", available: b?.available ?? "0" };
}

export { errorCode, floorTo, sizeForPercent } from "./demo-logic.ts";

export const recordApi = {
  set: (on: boolean, keepDays?: number) => invoke<void>("record_set", { on, keepDays: keepDays ?? null }),
  /** record the favourite pairs' trades in the background (tick chart history) */
  favorites: (on: boolean, pairs: string[]) => invoke<void>("record_favorites", { on, pairs }),
  /** trades of tick history loaded when a pair opens */
  tickHistory: (n: number) => invoke<void>("tick_history_set", { n }),
  info: () => invoke<string>("record_info").then((r) => JSON.parse(r) as { on: boolean; bytes: number; dir: string; journal_bytes?: number; journal_dir?: string }),
};

export interface RecordedDay { product: string; day: string; trade_bytes: number; book_bytes: number }
export interface ReplayStatus { active: boolean; product?: string; day?: string; start?: number; end?: number; clock?: number; speed?: number; paused?: boolean; finished?: boolean; has_book?: boolean }
export const REPLAY_SPEEDS = [1, 2, 5, 20, 100, 500];

export const replayApi = {
  days: () => invoke<string>("replay_days").then((r) => JSON.parse(r) as RecordedDay[]),
  start: (product: string, day: string) => invoke<string>("replay_start", { product, day }).then((r) => JSON.parse(r) as ReplayStatus),
  control: (c: { speed?: number; paused?: boolean; seekMs?: number }) =>
    invoke<string>("replay_control", { speed: c.speed ?? null, paused: c.paused ?? null, seekMs: c.seekMs ?? null }).then((r) => JSON.parse(r) as ReplayStatus),
  status: () => invoke<string>("replay_status").then((r) => JSON.parse(r) as ReplayStatus),
  stop: () => invoke<void>("replay_stop"),
  /** back to the live feed of the pair open in the window */
  live: (product: string) => invoke<void>("start_feed", { product }),
};

export interface StorageArea { id: "recordings" | "journal" | "webview" | "other"; path: string; bytes: number; files: number }
export const storageApi = {
  info: () => invoke<string>("storage_info").then((r) => JSON.parse(r) as StorageArea[]),
  clean: (what: string, olderDays?: number) => invoke<string>("storage_clean", { what, olderDays: olderDays ?? null }).then((r) => JSON.parse(r) as { freed: number; removed: number; skipped: number }),
};

/** "manual" | "strategy:<id>" | "grid:<n>:<batch>" → short label for tables. */
export function sourceLabel(src: string | undefined, manual: string, grid = "▦"): string {
  if (!src || src === "manual") return manual;
  const g = /^grid:(\d+):/.exec(src);
  return g ? `${grid} ${g[1]}` : `⚙ ${src.slice(9)}`;
}
