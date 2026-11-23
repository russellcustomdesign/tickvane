// Strategies: app calls (save, list, backtest); the format, builder metadata and summary live in strategy-logic.ts.
import { invoke } from "@tauri-apps/api/core";
import type { AlgoItem, AlgoMode, BacktestTrade, Inspect, SearchReport, StrategyDoc } from "./strategy-logic.ts";
export * from "./strategy-logic.ts";

export interface BacktestResult {
  strategy: string; product: string; source: string; from: number; to: number; start_equity: number; end_equity: number; net: number; net_pct: number;
  trades: number; wins: number; win_rate: number; avg_win: number; avg_loss: number; profit_factor: number | null; max_drawdown_pct: number; signals: number;
  open_positions: number; missing: string[]; list: BacktestTrade[]; equity: [number, number][]; bars?: [number, number, number, number, number][]; bar_s?: number;
}

export const strategyApi = {
  list: () => invoke<string>("strategy_list").then((r) => JSON.parse(r) as StrategyDoc[]),
  save: (doc: StrategyDoc) => invoke<string>("strategy_save", { text: JSON.stringify(doc) }).then((r) => JSON.parse(r) as StrategyDoc),
  remove: (id: string) => invoke<void>("strategy_delete", { id }),
  /** contract: futures contract size (base units) → longs and shorts with futures fees */
  backtest: (a: { doc: StrategyDoc; product: string; source: "recording" | "candles"; day?: string; days?: number; intervalS?: number; baseInc: string; quoteInc: string; offsetMin: number; contract?: string }) =>
    invoke<string>("backtest_run", { text: JSON.stringify(a.doc), product: a.product, source: a.source, day: a.day ?? null, days: a.days ?? null, intervalS: a.intervalS ?? null,
      baseInc: a.baseInc, quoteInc: a.quoteInc, offsetMin: a.offsetMin, contract: a.contract ?? null }).then((r) => JSON.parse(r) as BacktestResult),
  /** pairs: [pair, base increment, quote increment] */
  /** pairs: [pair, base increment, quote increment, futures contract size or ""] */
  search: (pairs: [string, string, string, string][], days: number, minWin: number) =>
    invoke<string>("strategy_search", { pairs, days, minWin }).then((r) => JSON.parse(r) as SearchReport),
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
