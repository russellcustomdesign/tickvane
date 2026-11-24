// Strategies: app calls (save, list, backtest); the format, builder metadata and summary live in strategy-logic.ts.
import { invoke } from "@tauri-apps/api/core";
import type { AlgoItem, AlgoMode, BacktestTrade, IndicatorDef, Inspect, StrategyDoc } from "./strategy-logic.ts";
import { isTick, normTick, type TickDoc } from "./tick-logic.ts";
export * from "./strategy-logic.ts";
export * from "./tick-logic.ts";

export interface BacktestResult {
  strategy: string; product: string; source: string; from: number; to: number; start_equity: number; end_equity: number; net: number; net_pct: number;
  trades: number; wins: number; win_rate: number; avg_win: number; avg_loss: number; profit_factor: number | null; max_drawdown_pct: number; signals: number;
  open_positions: number; missing: string[]; list: BacktestTrade[]; equity: [number, number][]; bars?: [number, number, number, number, number][]; bar_s?: number;
}

/** One indicator of the library: built in (read-only) or the owner's own. */
export interface IndicatorItem { builtin: boolean; def: IndicatorDef }
/** The indicator check on candles: bar times (s), closes and every line's values (null = not defined yet). */
export interface IndicatorCheck { times: number[]; close: (number | null)[]; lines: { name: string; values: (number | null)[] }[]; warmup: number }

export const indicatorApi = {
  list: () => invoke<string>("indicator_list").then((r) => JSON.parse(r) as IndicatorItem[]),
  save: (d: IndicatorDef) => invoke<string>("indicator_save", { text: JSON.stringify(d) }).then((r) => JSON.parse(r) as IndicatorDef),
  remove: (id: string) => invoke<void>("indicator_delete", { id }),
  check: (d: IndicatorDef, product: string, tf: number, params?: number[]) =>
    invoke<string>("indicator_check", { text: JSON.stringify(d), product, tf, params: params ?? null, bars: 300 }).then((r) => JSON.parse(r) as IndicatorCheck),
};

export const strategyApi = {
  /** candle strategies only */
  list: () => invoke<string>("strategy_list").then((r) => (JSON.parse(r) as unknown[]).filter((x) => !isTick(x)) as StrategyDoc[]),
  /** candle and tick strategies */
  listAll: () => invoke<string>("strategy_list").then((r) => (JSON.parse(r) as unknown[]).map((x) => (isTick(x) ? normTick(x) : x)) as (StrategyDoc | TickDoc)[]),
  save: (doc: StrategyDoc) => invoke<string>("strategy_save", { text: JSON.stringify(doc) }).then((r) => JSON.parse(r) as StrategyDoc),
  saveTick: (doc: TickDoc) => invoke<string>("strategy_save", { text: JSON.stringify(doc) }).then((r) => normTick(JSON.parse(r) as TickDoc)),
  remove: (id: string) => invoke<void>("strategy_delete", { id }),
  /** contract: futures contract size (base units) → longs and shorts with futures fees */
  backtest: (a: { doc: StrategyDoc; product: string; source: "recording" | "candles"; day?: string; days?: number; intervalS?: number; baseInc: string; quoteInc: string; offsetMin: number; contract?: string }) =>
    invoke<string>("backtest_run", { text: JSON.stringify(a.doc), product: a.product, source: a.source, day: a.day ?? null, days: a.days ?? null, intervalS: a.intervalS ?? null,
      baseInc: a.baseInc, quoteInc: a.quoteInc, offsetMin: a.offsetMin, contract: a.contract ?? null }).then((r) => JSON.parse(r) as BacktestResult),
  /** pairs: [pair, base increment, quote increment] */
};


export interface RuntimeItem { id: string; name: string; product: string; mode: AlgoMode; status: string; signals: number; last_signal: number; entry_now?: boolean; open: number; waiting?: number }
export interface RuntimeStatus { on: boolean; manual?: boolean; items: RuntimeItem[] }
/** Strategies running on the live market (demo account). */
export const runtimeApi = {
  configure: (items: AlgoItem[], manual: boolean) => invoke<string>("runtime_configure", { items, manual }).then((r) => JSON.parse(r) as RuntimeStatus),
  inspect: (id: string, product: string) => invoke<string>("runtime_inspect", { id, product }).then((r) => JSON.parse(r) as Inspect),
  start: () => invoke<string>("runtime_start").then((r) => JSON.parse(r) as RuntimeStatus),
  stop: () => invoke<string>("runtime_stop").then((r) => JSON.parse(r) as RuntimeStatus),
  status: () => invoke<string>("runtime_status").then((r) => JSON.parse(r) as RuntimeStatus),
};

/** The tree of the strategies window (folders, order, numbers) and the change log. */
export const layoutApi = {
  get: () => invoke<string>("strategy_layout_get").then((r) => JSON.parse(r) as unknown).catch(() => ({})),
  set: (layout: unknown) => invoke<void>("strategy_layout_set", { text: JSON.stringify(layout) }),
  log: (lines: string[]) => invoke<void>("strategy_changes_add", { lines }),
  changes: (n = 500) => invoke<string[]>("strategy_changes_read", { n }),
};

export interface TickSlot { id: string; name: string; type: string; role: string; product: string; waiting: string; note: string; note_at: number; live: boolean; last_trade: number; warm: boolean }
export interface TickStatus { slots: TickSlot[]; pairs: number }
/** Tick strategies on the live market: which are enabled (`algo` = the Algorithms switch) and what they wait for. */
export const ticksApi = {
  configure: (ids: string[], algo: boolean) => invoke<string>("ticks_configure", { ids, algo }).then((r) => JSON.parse(r) as TickStatus),
  status: () => invoke<string>("ticks_status").then((r) => JSON.parse(r) as TickStatus),
};

/** A closed trade of a strategy: why it entered and why it closed. */
export interface ReportTrade { id: number; strategy: string; product: string; qty: string; entry: string; exit: string; pnl: string; opened: number; closed: number; exit_reason: string; entry_reason: string }
export interface ReportOpen { id: number; strategy: string; product: string; qty: string; entry: string; opened: number; entry_reason: string }
export interface Report { trades: ReportTrade[]; open: ReportOpen[] }
/** Strategy results from the demo account (kept in a file, survive restarts). */
export const reportApi = { get: () => invoke<string>("strategy_report").then((r) => JSON.parse(r) as Report) };
