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
  /** copies of the own indicators the conditions use (the strategy works on its own) */
  indicators?: IndicatorDef[];
}
/** An own indicator: parameters with defaults and output lines (formulas), see src-tauri/crates/strategy-core/src/formula.rs. */
export interface IndicatorDef {
  id: string; name: string; description: string;
  params: { name: string; default: number }[];
  lines: { name: string; formula: string }[];
  /** draw on the price chart (same scale as the price) */
  price_scale: boolean;
}
export type EntryType = "market" | "limit" | "cloud";
export interface OrderPlan { type: EntryType; offset_pct: number; trigger_pct: number; ttl_min: number; cancel_on_lost: boolean; max_live: number }
/** Unfilled entries are never cancelled earlier than this (owner rule). */
export const MIN_ORDER_LIFE_MIN = 5;
export const DEFAULT_ORDER: OrderPlan = { type: "market", offset_pct: 0.3, trigger_pct: 1, ttl_min: 15, cancel_on_lost: true, max_live: 5 };
export const orderOf = (d: StrategyDoc): OrderPlan => ({ ...DEFAULT_ORDER, ...(d.order ?? {}) });
export interface Param { key: string; def: number | string; kind?: "side" | "side3" }
export type Group = "volume" | "price" | "book" | "levels" | "own" | "old";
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
  // the candle itself (closed bars of the chosen timeframe); own indicators come from the library (registerDefs)
  i("price", "levels", [], ["close", "open", "high", "low", "last"], 0, ">"),
];
export const GROUPS: Group[] = ["volume", "price", "book", "levels", "own"];
/** Indicator strategies run on candles: the builder offers the candle and own indicators (tick and order book
 * strategies come later as their own type). */
export const BUILDER_GROUPS: Group[] = ["levels", "own"];

/** Own indicators known to the builder: the library and the copies inside loaded strategies (id → definition). */
const DEFS = new Map<string, IndicatorDef>();
/** Make definitions known (the library replaces older copies with the same id). */
export function registerDefs(defs: IndicatorDef[] | undefined, replace = true) { for (const d of defs ?? []) if (replace || !DEFS.has(d.id)) DEFS.set(d.id, d); }
export const knownDefs = () => Array.from(DEFS.values());
export const defOf = (id: string) => DEFS.get(id);
/** Builder metadata of an own indicator. */
export function defMeta(d: IndicatorDef): FeatureMeta {
  return { key: `i:${d.id}`, id: d.id, ind: true, group: "own", unit: d.price_scale ? "quote" : "n", params: d.params.map((p) => ({ key: p.name, def: p.default })), outs: d.lines.map((l) => l.name), def: 0, op: ">" };
}
/** Ids an indicator may take (latin small letters, digits, _; not "price"). */
export const IND_ID = /^[a-z_][a-z0-9_]{0,23}$/;
/** A latin id from a name (other letters are dropped; a time stamp keeps it unique). */
export function makeIndId(name: string): string {
  const s = name.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^[_0-9]+|_+$/g, "").slice(0, 18);
  return s.length >= 2 && s !== "price" ? s : `ind_${Date.now().toString(36).slice(-6)}`;
}
/** Ids of the own indicators a strategy's conditions use. */
export function usedIds(doc: StrategyDoc): string[] {
  const out = new Set<string>();
  for (const c of [...doc.entry.conds, ...doc.exit.conds]) for (const o of [c, c.rhs]) if (o && o.tf !== undefined && o.f !== "price") out.add(o.f);
  return Array.from(out);
}
/** The strategy with up-to-date copies of the indicators it uses (from the library when known). */
export function withDefs(doc: StrategyDoc): StrategyDoc {
  const ids = usedIds(doc);
  const own = new Map((doc.indicators ?? []).map((d) => [d.id, d]));
  return { ...doc, indicators: ids.map((id) => DEFS.get(id) ?? own.get(id)).filter((d): d is IndicatorDef => !!d) };
}
export const OPS: Op[] = [">", "<", ">=", "<=", "cross_up", "cross_down", "rising", "falling", "within_pct"];
export const TIMEFRAMES = [60, 300, 900, 1800, 3600, 14400, 21600, 86400];

const PRICE_META = (): FeatureMeta => FEATURES.find((f) => f.key === "i:price") as FeatureMeta;
/** Meta of an operand: the candle, an own indicator (with a timeframe) or a live market measure. */
export function metaOf(o: Operand): FeatureMeta {
  if (o.tf !== undefined) {
    if (o.f === "price") return PRICE_META();
    const d = DEFS.get(o.f);
    if (d) return defMeta(d);
    // an indicator this app does not know (removed, or not loaded yet): show its id and its own fields
    return { key: `i:${o.f}`, id: o.f, ind: true, group: "own", unit: "n", params: [], outs: [String(o.out ?? "")], def: 0, op: ">" };
  }
  return FEATURES.find((f) => f.id === o.f && !f.ind) ?? FEATURES[0];
}
/** Meta by builder key ("m:<id>" / "i:<id>"). */
export function featureByKey(key: string): FeatureMeta {
  if (key.startsWith("i:") && key !== "i:price") { const d = DEFS.get(key.slice(2)); if (d) return defMeta(d); }
  return FEATURES.find((f) => f.key === key) ?? PRICE_META();
}

/** Unit of an operand's value (for labels and the summary). */
export function unitOf(o: Operand): Unit { return metaOf(o).unit; }

/** A fresh operand for a builder key ("m:<id>" or "i:<id>"). */
export function newOperand(key: string, tf = 900): Operand {
  const fm = featureByKey(key);
  const o: Operand = { f: fm.id };
  if (fm.ind) { o.tf = tf; o.out = fm.outs[0]; }
  for (const p of fm.params) o[p.key] = p.def;
  return o;
}
export function newCond(key: string, tf = 900): Cond {
  const fm = featureByKey(key);
  return { ...newOperand(fm.key, tf), op: fm.op, value: fm.def };
}
export const keyOf = (o: Operand) => metaOf(o).key;

export const base = (id: string, name: string): StrategyDoc => ({ v: 1, id, name, author: "manual", description: "", entry: { mode: "all", conds: [] }, exit: { mode: "any", conds: [] },
  size_quote: "50", tp_pct: 3, sl_pct: 1.2, max_positions: 1, cooldown_s: 120, hours: null });

/** Templates: none now (owner, 2026-11-23: the built-in indicators were removed; own indicators instead). */
export function templates(): StrategyDoc[] { return []; }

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
    const own = fm.group === "own";
    const ps = fm.params.map((p) => p.kind ? t(`strat.side.${String(o[p.key] ?? p.def)}`) : `${own ? p.key : t(`strat.p.${p.key}`)} ${n(+(o[p.key] as number ?? p.def))}`);
    const name = own ? (DEFS.get(o.f)?.name || o.f) : fm.ind ? t(`strat.i.${o.f}`) : t(`strat.f.${o.f}`);
    const outName = String(o.out ?? fm.outs[0]);
    const out = fm.ind && fm.outs.length > 1 ? ` · ${own ? outName : t(`strat.o.${outName}`)}` : "";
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
  lines: { f: string; name?: string; out: string; tf: number; params: string; points: [number, number][] }[] }

/** Missing entry conditions and whether the entry would fire now (all / any). */
export function entryState(ins: Inspect, mode: "all" | "any"): { met: number; total: number; ready: boolean } {
  const e = ins.conds.filter((c) => c.part === "entry");
  const met = e.filter((c) => c.ok || c.recent).length;
  return { met, total: e.length, ready: e.length > 0 && (mode === "all" ? met === e.length : met > 0) };
}


/** An indicator error from the core ("line 2: unknown name xx (at 5)") in the owner's language; `line` from 0. */
export function formulaError(raw: string, t: T): { line: number | null; text: string } {
  const m = /^line (\d+): (.*) \(at (\d+)\)$/.exec(raw.trim());
  const msg = m ? m[2] : raw.trim();
  const tr = (x: string): string => {
    let r: RegExpExecArray | null;
    if ((r = /^unknown function (\w+)$/.exec(x))) return t("ind.err.unknown_function", { name: r[1] });
    if ((r = /^unknown name (\w+)$/.exec(x))) return t("ind.err.unknown_name", { name: r[1] });
    if ((r = /^unexpected character '(.)'$/.exec(x))) return t("ind.err.char", { c: r[1] });
    if ((r = /^(\w+) takes (.+?) argument/.exec(x))) return t("ind.err.args", { name: r[1], n: r[2] });
    if ((r = /^(\w+): the window must be/.exec(x))) return t("ind.err.window", { name: r[1] });
    if ((r = /^bad number (.+)$/.exec(x))) return t("ind.err.number", { x: r[1] });
    if (x === "formula ends too early") return t("ind.err.ends");
    if (x === "')' expected") return t("ind.err.paren");
    if (x === "unexpected text after the formula") return t("ind.err.extra");
    if (x === "empty formula") return t("ind.err.empty");
    if (x === "value expected") return t("ind.err.value");
    if (/too deeply nested|longer than/.test(x)) return t("ind.err.long");
    if (/^line name|^parameter|^indicator id/.test(x)) return t("ind.err.names");
    if (x === "an indicator needs at least one line") return t("ind.err.no_lines");
    return x;
  };
  return m ? { line: +m[1] - 1, text: `${t("ind.err.where", { line: m[1], pos: m[3] })}: ${tr(msg)}` } : { line: null, text: tr(msg) };
}

/** Starting points for own indicators (copied into the editor; not built in). */
export function indicatorExamples(t: T): IndicatorDef[] {
  return [
    { id: "my_ema", name: t("ind.ex.ema"), description: t("ind.ex.ema.desc"), params: [{ name: "n", default: 20 }], lines: [{ name: "value", formula: "ema(close, n)" }], price_scale: true },
    { id: "my_rsi", name: t("ind.ex.rsi"), description: t("ind.ex.rsi.desc"), params: [{ name: "n", default: 14 }], price_scale: false, lines: [
      { name: "up", formula: "max(change(close), 0)" }, { name: "dn", formula: "max(-change(close), 0)" },
      { name: "value", formula: "if(rma(dn, n) == 0, 100, 100 - 100 / (1 + rma(up, n) / rma(dn, n)))" }] },
    { id: "my_bb", name: t("ind.ex.bb"), description: t("ind.ex.bb.desc"), params: [{ name: "n", default: 20 }, { name: "k", default: 2 }], price_scale: true, lines: [
      { name: "mid", formula: "sma(close, n)" }, { name: "upper", formula: "mid + k * stdev(close, n)" }, { name: "lower", formula: "mid - k * stdev(close, n)" }] },
    { id: "my_macd", name: t("ind.ex.macd"), description: t("ind.ex.macd.desc"), params: [{ name: "fast", default: 12 }, { name: "slow", default: 26 }, { name: "sig", default: 9 }], price_scale: false, lines: [
      { name: "macd", formula: "ema(close, fast) - ema(close, slow)" }, { name: "signal", formula: "ema(macd, sig)" }, { name: "hist", formula: "macd - signal" }] },
  ];
}
