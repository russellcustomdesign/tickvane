// Strategy format v1 (pure logic, no app calls) (same JSON as src-tauri/crates/strategy-core/src/schema.rs), builder metadata and templates.

export type Op = ">" | "<" | ">=" | "<=" | "cross_up" | "cross_down" | "rising" | "falling" | "within_pct";
/** One side of a condition: a live market measure (no `tf`) or an indicator on closed bars of timeframe `tf`. */
export interface Operand { f: string; tf?: number; out?: string; [param: string]: string | number | Operand | undefined }
export interface Cond extends Operand { op: Op; value: number; rhs?: Operand; bars?: number; recent?: number }
export interface Rule { mode: "all" | "any"; conds: Cond[] }
export interface StrategyDoc {
  v: 1; id: string; name: string; author: string; description: string; entry: Rule; exit: Rule;
  size_quote: string; tp_pct: number | null; sl_pct: number | null; max_positions: number; cooldown_s: number; hours: { from: number; to: number } | null;
  /** how entries are placed (files written before it existed: at market) */
  order?: OrderPlan;
  /** long (buy, then sell) or short (sell first — futures only); missing = long */
  side?: "long" | "short";
}
export type EntryType = "market" | "limit" | "cloud";
export interface OrderPlan { type: EntryType; offset_pct: number; trigger_pct: number; ttl_min: number; cancel_on_lost: boolean; max_live: number }
/** Unfilled entries are never cancelled earlier than this (owner rule). */
export const MIN_ORDER_LIFE_MIN = 5;
export const DEFAULT_ORDER: OrderPlan = { type: "market", offset_pct: 0.3, trigger_pct: 1, ttl_min: 15, cancel_on_lost: true, max_live: 5 };
export const orderOf = (d: StrategyDoc): OrderPlan => ({ ...DEFAULT_ORDER, ...(d.order ?? {}) });
export interface Param { key: string; def: number | string; kind?: "side" | "side3" }
export type Group = "volume" | "price" | "book" | "trend" | "osc" | "volat" | "levels" | "vind" | "futures" | "old";
export type Unit = "x" | "pct" | "n" | "quote" | "rsi" | "pts" | "dir" | "vol" | "rate";
export interface FeatureMeta { key: string; id: string; ind: boolean; group: Group; unit: Unit; params: Param[]; outs: string[]; def: number; op: Op; hidden?: boolean }

const m = (id: string, group: Group, unit: Unit, params: Param[], def: number, op: Op, hidden = false): FeatureMeta => ({ key: `m:${id}`, id, ind: false, group, unit, params, outs: [], def, op, hidden });
const i = (id: string, group: Group, params: [string, number][], outs: string[], def: number, op: Op): FeatureMeta =>
  ({ key: `i:${id}`, id, ind: true, group, unit: "quote", params: params.map(([key, d]) => ({ key, def: d })), outs, def, op });

/** Live market measures (seconds windows) and indicators on closed bars (with a timeframe). Same ids as the Rust core. */
export const FEATURES: FeatureMeta[] = [
  m("volume_ratio", "volume", "x", [{ key: "w", def: 60 }, { key: "base", def: 3600 }], 3, ">"),
  m("buy_share", "volume", "pct", [{ key: "w", def: 60 }], 60, ">"),
  m("trade_count", "volume", "n", [{ key: "w", def: 60 }], 100, ">"),
  m("trade_rate", "volume", "rate", [{ key: "w", def: 60 }], 5, ">"),
  m("trade_accel", "volume", "x", [{ key: "w", def: 10 }, { key: "base", def: 300 }], 3, ">"),
  m("big_trade", "volume", "quote", [{ key: "w", def: 60 }], 10000, ">"),
  m("big_count", "volume", "n", [{ key: "w", def: 60 }, { key: "min_quote", def: 10000 }], 3, ">="),
  m("big_volume", "volume", "quote", [{ key: "w", def: 60 }, { key: "min_quote", def: 10000 }], 50000, ">"),
  m("price_change", "price", "pct", [{ key: "w", def: 300 }], 1, ">"),
  m("break_high", "price", "pct", [{ key: "w", def: 900 }], 0, ">"),
  m("break_low", "price", "pct", [{ key: "w", def: 900 }], 0, ">"),
  m("from_high", "price", "pct", [{ key: "w", def: 900 }], 2, ">"),
  m("book_imbalance", "book", "pct", [{ key: "levels", def: 10 }], 35, ">"),
  m("spread", "book", "pct", [], 0.05, "<="),
  m("depth", "book", "quote", [{ key: "side", def: "both", kind: "side3" }, { key: "range_pct", def: 0.1 }], 100000, ">"),
  m("wall", "book", "x", [{ key: "side", def: "bid", kind: "side" }, { key: "range_pct", def: 0.5 }], 5, ">"),
  m("wall_eaten", "book", "pct", [{ key: "side", def: "ask", kind: "side" }, { key: "range_pct", def: 0.3 }, { key: "w", def: 30 }], 70, ">"),
  // older live measures, kept for saved strategies (the indicators below replace them)
  m("sma_cross", "old", "pct", [{ key: "fast", def: 9 }, { key: "slow", def: 21 }], 0, "cross_up", true),
  m("ema_dist", "old", "pct", [{ key: "n", def: 20 }], 0, ">", true),
  m("rsi", "old", "rsi", [{ key: "n", def: 14 }], 30, "cross_up", true),
  m("vwap_dist", "old", "pct", [], 0, "<", true),
  m("boll_pos", "old", "pct", [{ key: "n", def: 20 }, { key: "k", def: 2 }], 0, "<", true),
  // indicators (closed bars of the chosen timeframe)
  i("price", "levels", [], ["close", "open", "high", "low", "last"], 0, ">"),
  i("ema", "trend", [["n", 20]], ["value", "slope"], 0, ">"),
  i("sma", "trend", [["n", 20]], ["value", "slope"], 0, ">"),
  i("wma", "trend", [["n", 20]], ["value", "slope"], 0, ">"),
  i("macd", "trend", [["fast", 12], ["slow", 26], ["signal", 9]], ["macd", "signal", "hist"], 0, "cross_up"),
  i("adx", "trend", [["n", 14], ["smooth", 14]], ["adx", "plus_di", "minus_di"], 20, ">"),
  i("supertrend", "trend", [["atr", 10], ["mult", 3]], ["dir", "line"], 0, ">"),
  i("psar", "trend", [["start", 0.02], ["step", 0.02], ["max", 0.2]], ["dir", "value"], 0, ">"),
  i("ichimoku", "trend", [["tenkan", 9], ["kijun", 26], ["senkou", 52], ["shift", 26]], ["cloud", "tenkan", "kijun", "span_a", "span_b"], 0, ">"),
  i("rsi", "osc", [["n", 14]], ["value"], 30, "cross_up"),
  i("stoch", "osc", [["k", 14], ["smooth", 3], ["d", 3]], ["k", "d"], 20, "cross_up"),
  i("stoch_rsi", "osc", [["rsi", 14], ["stoch", 14], ["k", 3], ["d", 3]], ["k", "d"], 20, "cross_up"),
  i("cci", "osc", [["n", 20]], ["value"], -100, "cross_up"),
  i("roc", "osc", [["n", 12]], ["value"], 0, ">"),
  i("willr", "osc", [["n", 14]], ["value"], -80, "cross_up"),
  i("mfi", "osc", [["n", 14]], ["value"], 20, "cross_up"),
  i("atr", "volat", [["n", 14]], ["pct", "value"], 1, ">"),
  i("bb", "volat", [["n", 20], ["k", 2]], ["pctb", "upper", "mid", "lower", "width"], 0, "<"),
  i("keltner", "volat", [["ema", 20], ["atr", 20], ["mult", 2]], ["upper", "mid", "lower"], 0, ">"),
  i("donchian", "volat", [["n", 20]], ["upper", "lower", "mid"], 0, ">"),
  i("chop", "volat", [["n", 14]], ["value"], 38.2, "<"),
  i("prev_day", "levels", [], ["high", "low", "open", "close"], 0, ">"),
  i("prev_week", "levels", [], ["high", "low", "open", "close"], 0, ">"),
  i("pivot_hl", "levels", [["left", 3], ["right", 3]], ["high", "low"], 0, ">"),
  i("pivots", "levels", [], ["p", "r1", "r2", "r3", "s1", "s2", "s3"], 0, ">"),
  i("opening_range", "levels", [["minutes", 30], ["hour", 0]], ["high", "low"], 0, ">"),
  i("rvol", "vind", [["n", 20]], ["value"], 1.5, ">"),
  i("obv", "vind", [["n", 20]], ["value", "sma"], 0, ">"),
  i("cmf", "vind", [["n", 20]], ["value"], 0, "cross_up"),
  i("vwap", "vind", [["hour", 0]], ["value", "dist"], 0, ">"),
  i("avwap", "vind", [["anchor", 0]], ["value", "dist"], 0, ">"),
  i("volume_profile", "vind", [["period", 0], ["bins", 50], ["va", 70]], ["poc", "vah", "val"], 0, ">"),
  i("delta", "vind", [], ["delta", "cvd"], 0, ">"),
  i("open_interest", "futures", [], ["value", "change"], 0, ">"),
  i("funding", "futures", [], ["value"], 0, ">"),
  i("liquidations", "futures", [], ["long", "short"], 0, ">"),
];
export const GROUPS: Group[] = ["volume", "price", "book", "trend", "osc", "volat", "levels", "vind", "futures"];
/** Indicator strategies run on candles: the builder offers candle indicators only (tick and order book strategies
 * come later as their own type). */
export const BUILDER_GROUPS: Group[] = ["trend", "osc", "volat", "levels", "vind", "futures"];
export const OPS: Op[] = [">", "<", ">=", "<=", "cross_up", "cross_down", "rising", "falling", "within_pct"];
export const TIMEFRAMES = [60, 300, 900, 1800, 3600, 14400, 21600, 86400];

/** Meta of an operand: an indicator when it has a timeframe (the old live `rsi` has none). */
export function metaOf(o: Operand): FeatureMeta {
  const ind = o.tf !== undefined;
  return FEATURES.find((f) => f.id === o.f && f.ind === ind) ?? FEATURES.find((f) => f.id === o.f) ?? FEATURES[0];
}
export const featureMeta = (id: string) => FEATURES.find((f) => f.id === id) ?? FEATURES[0];

const PCT_OUTS = new Set(["slope", "pct", "width", "dist", "pctb", "change"]);
const PTS_IDS = new Set(["rsi", "stoch", "stoch_rsi", "mfi", "chop", "adx", "cci", "willr"]);
/** Unit of an operand's value (for labels and the summary). */
export function unitOf(o: Operand): Unit {
  const fm = metaOf(o);
  if (!fm.ind) return fm.unit;
  const out = String(o.out ?? fm.outs[0]);
  if (PCT_OUTS.has(out) || o.f === "roc" || o.f === "funding") return "pct";
  if (PTS_IDS.has(o.f)) return "pts";
  if (out === "dir" || out === "cloud") return "dir";
  if (o.f === "rvol") return "x";
  if (["obv", "delta", "open_interest", "liquidations"].includes(o.f)) return "vol";
  return "quote";
}

/** A fresh operand for a builder key ("m:<id>" or "i:<id>"). */
export function newOperand(key: string, tf = 900): Operand {
  const fm = FEATURES.find((f) => f.key === key) ?? FEATURES[0];
  const o: Operand = { f: fm.id };
  if (fm.ind) { o.tf = tf; o.out = fm.outs[0]; }
  for (const p of fm.params) o[p.key] = p.def;
  return o;
}
export function newCond(key: string, tf = 900): Cond {
  const fm = FEATURES.find((f) => f.key === key) ?? FEATURES.find((f) => f.id === key) ?? FEATURES[0];
  return { ...newOperand(fm.key, tf), op: fm.op, value: fm.def };
}
export const keyOf = (o: Operand) => metaOf(o).key;

const base = (id: string, name: string): StrategyDoc => ({ v: 1, id, name, author: "manual", description: "", entry: { mode: "all", conds: [] }, exit: { mode: "any", conds: [] },
  size_quote: "50", tp_pct: 3, sl_pct: 1.2, max_positions: 1, cooldown_s: 120, hours: null });

/** Templates (names are i18n keys strat.tpl.<id>). TP covers the round-trip taker fees (0.9 % + 0.9 %). */
export function templates(): StrategyDoc[] {
  const mk = (id: string, conds: Cond[], extra: Partial<StrategyDoc> = {}): StrategyDoc => ({ ...base(id, id), entry: { mode: "all", conds }, ...extra });
  const ind = (f: string, tf: number, params: Record<string, number> = {}, out?: string): Operand => ({ ...newOperand(`i:${f}`, tf), ...params, ...(out ? { out } : {}) });
  const c = (o: Operand, op: Op, value: number, more: Partial<Cond> = {}): Cond => ({ ...o, op, value, ...more });
  return [
    mk("volume_breakout", [c(ind("rvol", 300, { n: 20 }), ">", 3), c(ind("price", 300, {}, "close"), ">", 0, { rhs: ind("donchian", 300, { n: 12 }, "upper") })]),
    mk("rsi_rebound", [c(ind("rsi", 300), "cross_up", 30), c(ind("vwap", 300, {}, "dist"), "<", 0)],
      { exit: { mode: "any", conds: [c(ind("rsi", 300), ">", 70)] }, tp_pct: 3, sl_pct: 1.5 }),
    mk("mtf_1m_15m", [
      c(ind("ema", 900, { n: 20 }), ">", 0, { rhs: ind("ema", 900, { n: 50 }) }),
      c(ind("price", 60, {}, "close"), "cross_up", 0, { rhs: ind("vwap", 60) }),
      c(ind("rvol", 60, { n: 20 }), ">", 1.5),
    ], { tp_pct: 3, sl_pct: 1.2 }),
    mk("mtf_15m_1h", [
      c(ind("price", 3600, {}, "close"), ">", 0, { rhs: ind("ema", 3600, { n: 50 }) }),
      c(ind("adx", 3600, { n: 14, smooth: 14 }), ">", 20),
      c(ind("price", 900, {}, "close"), ">", 0, { rhs: ind("donchian", 900, { n: 20 }, "upper") }),
    ], { tp_pct: 4, sl_pct: 1.5, cooldown_s: 900 }),
    mk("mtf_1h_4h", [
      c(ind("price", 14400, {}, "close"), ">", 0, { rhs: ind("ema", 14400, { n: 50 }) }),
      c(ind("ema", 14400, { n: 50 }), "rising", 0, { bars: 1 }),
      c(ind("rsi", 3600, { n: 14 }), "cross_up", 50),
    ], { tp_pct: 5, sl_pct: 2, cooldown_s: 3600 }),
  ];
}

/** Tick and order book strategies: their own type with its own logic for the tick chart (coming). */
export const TICK_TEMPLATES = ["imbalance", "wall_eaten"];

/** Latin id from a name (Cyrillic and other letters are dropped; a time stamp keeps it unique). */
export function makeId(name: string): string {
  const s = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40);
  return s.length >= 3 ? s : `strategy-${Date.now().toString(36)}`;
}

/** Candle periods for the history test: [days, candle seconds]. */
export const CANDLE_PERIODS: [number, number][] = [[1, 60], [7, 300], [30, 900], [90, 3600], [365, 14400]];

/** Coinbase taker fee per side (entry tier); strategies enter and exit at market. */
export const TAKER = 0.009;
/** Net result of a price move after taker fees on entry and exit, in % of the amount spent. */
export function netPct(movePct: number): number {
  return ((1 + movePct / 100) * (1 - TAKER) / (1 + TAKER) - 1) * 100;
}

type T = (key: string, vars?: Record<string, string | number>) => string;

/** Plain-language summary of a strategy (lines). */
/** Text of operands and conditions in the owner's language (summary, chart). */
export function condText(t: T, locale: string, quote = "USD") {
  const n = (x: number, d = 2) => x.toLocaleString(locale, { maximumFractionDigits: d });
  const tfName = (tf: number) => t(`strat.tf.${tf}`);
  const unitText = (u: Unit) => (u === "pct" ? " %" : u === "x" ? "×" : u === "quote" ? ` ${quote}` : "");
  const operand = (o: Operand) => {
    const fm = metaOf(o);
    const ps = fm.params.map((p) => p.kind ? t(`strat.side.${String(o[p.key] ?? p.def)}`) : `${t(`strat.p.${p.key}`)} ${n(+(o[p.key] as number ?? p.def))}`);
    const name = fm.ind ? t(`strat.i.${o.f}`) : t(`strat.f.${o.f}`);
    const out = fm.ind && fm.outs.length > 1 ? ` · ${t(`strat.o.${String(o.out ?? fm.outs[0])}`)}` : "";
    const head = fm.ind ? `${name}${out} [${tfName(o.tf ?? 60)}]` : name;
    return `${head}${ps.length ? ` (${ps.join(", ")})` : ""}`;
  };
  const cond = (c: Cond) => {
    const lhs = operand(c);
    let txt: string;
    if (c.op === "rising" || c.op === "falling") txt = `${lhs} ${t(`strat.op.${c.op}`)} ${c.bars ?? 3} ${t("strat.bars_word")}`;
    else if (c.op === "within_pct") txt = `${lhs} ${t("strat.op.within_pct")} ${n(c.value)} % ${t("strat.sum.of")} ${c.rhs ? operand(c.rhs) : "?"}`;
    else txt = `${lhs} ${t(`strat.op.${c.op}`)} ${c.rhs ? operand(c.rhs) : `${n(c.value)}${unitText(unitOf(c))}`}`;
    return c.recent ? `${txt} ${t("strat.sum.recent", { n: c.recent })}` : txt;
  };
  return { operand, cond, n };
}

export function describe(doc: StrategyDoc, t: T, locale: string, quote = "USD"): string[] {
  const { cond, n } = condText(t, locale, quote);
  const rule = (r: Rule) => r.conds.map(cond).join(` ${t(r.mode === "all" ? "strat.sum.and" : "strat.sum.or")} `);
  const out: string[] = [];
  if (doc.entry.conds.length) out.push(`${t("strat.sum.buy")}: ${rule(doc.entry)}.`);
  if (doc.exit.conds.length) out.push(`${t("strat.sum.sell")}: ${rule(doc.exit)}.`);
  const size = +doc.size_quote || 0;
  if (doc.tp_pct !== null) out.push(t("strat.sum.tp", { pct: n(doc.tp_pct), net: n(netPct(doc.tp_pct)), money: n(size * netPct(doc.tp_pct) / 100) }));
  if (doc.sl_pct !== null) out.push(t("strat.sum.sl", { pct: n(doc.sl_pct), net: n(netPct(-doc.sl_pct)), money: n(size * netPct(-doc.sl_pct) / 100) }));
  if (doc.tp_pct === null && doc.sl_pct === null && !doc.exit.conds.length) out.push(t("strat.sum.no_exit"));
  out.push(t("strat.sum.limits", { quote, size: n(size), positions: doc.max_positions, pause: doc.cooldown_s }));
  const o = orderOf(doc);
  if (o.type !== "market") {
    out.push(t(`strat.sum.order.${o.type}`, { offset: n(o.offset_pct), trigger: n(o.trigger_pct), ttl: o.ttl_min, live: o.max_live })
      + (o.cancel_on_lost ? " " + t("strat.sum.order.lost", { min: MIN_ORDER_LIFE_MIN }) : ""));
  }
  if (doc.hours) out.push(t("strat.sum.hours", { from: doc.hours.from, to: doc.hours.to }));
  const ops = [...doc.entry.conds, ...doc.exit.conds].flatMap((c) => (c.rhs ? [c as Operand, c.rhs] : [c as Operand])).map(metaOf);
  if (ops.some((x) => !x.ind && (x.group === "book" || ["buy_share", "trade_count", "big_trade", "trade_rate", "trade_accel", "big_count", "big_volume"].includes(x.id)))) out.push(t("strat.sum.needs_ticks"));
  if (ops.some((x) => x.group === "futures")) out.push(t("strat.sum.needs_futures"));
  return out;
}

/** Strategy enabled on a pair: "trade" trades on its own, "signal" only tells the owner (manual trading). */
export type AlgoMode = "trade" | "signal";
export type AlgoItem = [string, string, AlgoMode];
/** Settings written before modes existed hold [id, pair]: those strategies traded. */
export function normAlgoItems(v: unknown[]): AlgoItem[] {
  return v.filter((x): x is string[] => Array.isArray(x) && typeof x[0] === "string" && typeof x[1] === "string")
    .map((x) => [x[0], x[1], x[2] === "signal" ? "signal" : "trade"] as AlgoItem);
}
/** What the runtime gets: trading strategies only with algorithms on, signals only with manual trading on. */
export function runnable(items: AlgoItem[], algoOn: boolean, manualOn: boolean): AlgoItem[] {
  return items.filter((x) => (x[2] === "trade" ? algoOn : manualOn));
}

export interface BacktestTrade { position: number; opened: number; closed: number; qty: string; entry: string; exit: string; pnl: number; reason: string; side?: "long" | "short" }

/** Conditions and indicator lines of a running strategy, for the chart. */
export interface Inspect { entry_now: boolean; price: number | null; conds: { part: "entry" | "exit"; i: number; ok: boolean; recent: boolean; seen: boolean; lhs: number | null; rhs: number | null }[];
  lines: { f: string; out: string; tf: number; params: string; points: [number, number][] }[] }

/** Missing entry conditions and whether the entry would fire now (all / any). */
export function entryState(ins: Inspect, mode: "all" | "any"): { met: number; total: number; ready: boolean } {
  const e = ins.conds.filter((c) => c.part === "entry");
  const met = e.filter((c) => c.ok || c.recent).length;
  return { met, total: e.length, ready: e.length > 0 && (mode === "all" ? met === e.length : met > 0) };
}


/** Strategy search (Strategies window): variants tested on Coinbase candles, train (first 2/3) + check (last 1/3). */
export interface SearchPart { trades: number; wins: number; win_rate: number; net: number; ret?: number }
export interface SearchScore { family: string; tf: number; product: string; train: SearchPart; check: SearchPart; all: SearchPart; strategy: StrategyDoc }
export interface SearchReport { days: number; tested: number; min_win: number; picked: SearchScore[]; near: SearchScore[] }
export const SEARCH_FAMILIES = ["rsi_dip", "bb_bounce", "stoch_trend", "cci_trend", "keltner_bounce", "ema_pullback", "volume_breakout", "macd_trend",
  // shorts (futures only)
  "rsi_peak", "bb_top", "stoch_down", "cci_down", "keltner_top", "ema_pullback_down", "macd_down"];
export const SEARCH_PAIRS = ["BTC-USD", "ETH-USD", "SOL-USD", "XRP-USD", "DOGE-USD"];

/** The found variant as a strategy to save: readable name, id per family + pair + timeframe, test results in the description. */
export function searchDoc(s: SearchScore, t: T, locale: string, days: number, label = s.product): StrategyDoc {
  const n = (x: number, d = 1) => x.toLocaleString(locale, { maximumFractionDigits: d });
  const quote = s.product.endsWith("-CDE") ? "USD" : s.product.split("-")[1] ?? "USD";
  const name = `★ ${t(`search.family.${s.family}`)} · ${label} · ${t(`strat.tf.${s.tf}`)}`;
  const description = `${t(`search.desc.${s.family}`)}\n${t("search.desc.stats", { days, trades: s.all.trades, win: n(s.all.win_rate), net: n(s.all.net, 2), quote,
    check_win: n(s.check.win_rate), check_trades: s.check.trades, check_net: n(s.check.net, 2) })}`;
  return { ...s.strategy, id: `auto-${s.family}-${s.product}-${s.tf}`.toLowerCase().replace(/[^a-z0-9_-]+/g, "-").slice(0, 60), name, description };
}
