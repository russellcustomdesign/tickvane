// Strategies window: a tree of folders with every strategy (candle and tick), settings tabs of the picked one(s),
// the management buttons and a hint line; own indicators (formulas), manual trading and AI are separate sections.
import { gridStops } from "./trading.ts";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState, type MouseEvent as RMouseEvent } from "react";
import { useI18n } from "./i18n.tsx";
import { tzOffsetMs } from "./sessions.ts";
import { replayApi, type RecordedDay } from "./demo.ts";
import { layoutApi, runtimeApi, ticksApi, type RuntimeStatus, type TickDiag, type TickSlot } from "./strategies.ts";
import { TICK_TYPES, changeLines, changedKeys, clampVal, isTick, newTick, normTick, paramByKey, tickProblems, type TickDoc, type TickVal } from "./tick-logic.ts";
import { ROOT, addItem, aiFolders, children, deleteFolder, flatten, move, moveTo, newFolder, normLayout, range, removeItem, renameFolder, renumber, strategiesIn, toggleFolder, type Key, type Layout } from "./strategy-tree.ts";
import { TickEditor } from "./TickEditor.tsx";
import { AiPane } from "./AiPane.tsx";
import { DEFAULT_ORDER, MIN_ORDER_LIFE_MIN, orderOf, runnable, type AlgoItem, type AlgoMode, type OrderPlan } from "./strategy-logic.ts";
import { SimChart } from "./SimChart.tsx";
import { IndicatorsPane } from "./IndicatorsPane.tsx";
import { isFutures, pairLabel, type Market, type ProductRow } from "./feed.ts";
import type { TradePrefs } from "./Workspace.tsx";
import { MAX_GRIDS, gridName, gridOrders, type Grid } from "./trading.ts";
import { bindingLabel } from "./hotkeys.ts";
import { BUILDER_GROUPS, base, defOf, indicatorApi, knownDefs, registerDefs, withDefs, type IndicatorItem, CANDLE_PERIODS, FEATURES, OPS, TIMEFRAMES, describe, keyOf, makeId, metaOf, newCond, newOperand, strategyApi, unitOf, type BacktestResult, type Cond, type Operand, type Rule, type StrategyDoc } from "./strategies.ts";

interface Props {
  onClose: () => void; product: string; incs: (pair: string) => { base: string; quote: string; contract?: string } | null; timeZone: string;
  prefs: TradePrefs; runtime: RuntimeStatus | null; onAlgoStart: () => void; onAlgoStop: () => void;
  /** the market of the window (search pairs come from it) and its product list */
  market: Market; products: ProductRow[] | null;
}

const clone = (d: StrategyDoc): StrategyDoc => JSON.parse(JSON.stringify(d)) as StrategyDoc;
/** New conditions start with the first own indicator (or the candle price when there is none yet). */
const firstKey = () => { const d = knownDefs()[0]; return d ? `i:${d.id}` : "i:price"; };
/** An empty strategy with one condition. */
const freshDoc = (name: string): StrategyDoc => ({ ...base("", name), entry: { mode: "all", conds: [newCond(firstKey(), 900)] }, exit: { mode: "any", conds: [] } });

/** Picks a measure or indicator and edits its timeframe, settings and output line. */
function OperandEditor({ o, onChange }: { o: Operand; onChange: (o: Operand) => void }) {
  const { t } = useI18n();
  const fm = metaOf(o);
  const key = keyOf(o);
  return (
    <>
      <select className="cond-f" value={key} onChange={(e) => onChange(newOperand(e.target.value, o.tf ?? 900))} aria-label={t("strat.feature")}>
        {BUILDER_GROUPS.map((g) => {
          // own indicators: the library and the copies inside this strategy
          const items = g === "own" ? knownDefs().map((d) => [`i:${d.id}`, d.name || d.id]) : FEATURES.filter((f) => f.group === g && (!f.hidden || f.key === key)).map((f) => [f.key, f.ind ? t(`strat.i.${f.id}`) : t(`strat.f.${f.id}`)]);
          if (g === "own" && fm.group === "own" && !items.some(([k]) => k === key)) items.push([key, `${o.f} ?`]);
          return (
            <optgroup key={g} label={t(`strat.group.${g}`)}>
              {items.length === 0 ? <option disabled value="">{t("ind.none_yet")}</option> : items.map(([k, label]) => <option key={k} value={k}>{label}</option>)}
            </optgroup>
          );
        })}
        {!fm.ind && <optgroup label={t("strat.group.old")}><option value={fm.key}>{t(`strat.f.${fm.id}`)}</option></optgroup>}
      </select>
      {fm.ind && (
        <select className="cond-tf" value={o.tf} onChange={(e) => onChange({ ...o, tf: +e.target.value })} aria-label={t("strat.tf")}>
          {TIMEFRAMES.map((x) => <option key={x} value={x}>{t(`strat.tf.${x}`)}</option>)}
        </select>
      )}
      {fm.params.map((p) => p.kind ? (
        <select key={p.key} value={String(o[p.key] ?? p.def)} onChange={(e) => onChange({ ...o, [p.key]: e.target.value })} aria-label={t(`strat.p.${p.key}`)}>
          {p.kind === "side3" && <option value="both">{t("strat.side.both")}</option>}
          <option value="bid">{t("strat.side.bid")}</option><option value="ask">{t("strat.side.ask")}</option>
        </select>
      ) : (
        <label key={p.key} className="param">{fm.group === "own" ? p.key : t(`strat.p.${p.key}`)}
          <input inputMode="decimal" value={String(o[p.key] ?? p.def)} onChange={(e) => onChange({ ...o, [p.key]: +e.target.value.replace(",", ".") || 0 })} />
        </label>
      ))}
      {fm.ind && fm.outs.length > 1 && (
        <select className="cond-out" value={String(o.out ?? fm.outs[0])} onChange={(e) => onChange({ ...o, out: e.target.value })} aria-label={t("strat.out")}>
          {fm.outs.map((x) => <option key={x} value={x}>{fm.group === "own" ? x : t(`strat.o.${x}`)}</option>)}
        </select>
      )}
    </>
  );
}

function CondRow({ c, onChange, onRemove }: { c: Cond; onChange: (c: Cond) => void; onRemove: () => void }) {
  const { t } = useI18n();
  const fm = metaOf(c);
  const lhsOf = (o: Operand): Cond => ({ ...o, op: c.op, value: c.value, ...(c.rhs ? { rhs: c.rhs } : {}), ...(c.bars ? { bars: c.bars } : {}), ...(c.recent ? { recent: c.recent } : {}) });
  const ops = OPS.filter((o) => fm.ind || (o !== "rising" && o !== "falling"));
  const series = c.op === "rising" || c.op === "falling";
  const within = c.op === "within_pct";
  const setOp = (op: Cond["op"]) => {
    const n: Cond = { ...c, op };
    if (op === "within_pct" && !n.rhs) { n.rhs = newOperand("i:price", c.tf ?? 900); n.value = 0.5; }
    if (op === "rising" || op === "falling") { delete n.rhs; n.bars = n.bars ?? 3; }
    onChange(n);
  };
  const unit = unitOf(c);
  return (
    <div className="cond-row">
      <OperandEditor o={c} onChange={(o) => { const n = lhsOf(o); if (!metaOf(o).ind && (n.op === "rising" || n.op === "falling")) n.op = ">"; if (keyOf(o) !== keyOf(c)) { n.op = metaOf(o).op; n.value = metaOf(o).def; } onChange(n); }} />
      <select className="cond-op" value={c.op} onChange={(e) => setOp(e.target.value as Cond["op"])} aria-label={t("strat.op")}>
        {ops.map((o) => <option key={o} value={o}>{t(`strat.op.${o}`)}</option>)}
      </select>
      {series && <label className="param">{t("strat.bars")}<input inputMode="numeric" value={c.bars ?? 3} onChange={(e) => onChange({ ...c, bars: Math.max(1, Math.min(50, +e.target.value.replace(/\D/g, "") || 1)) })} /></label>}
      {within && <label className="param">%<input className="cond-v" inputMode="decimal" value={String(c.value)} onChange={(e) => onChange({ ...c, value: +e.target.value.replace(",", ".") || 0 })} /></label>}
      {!series && !within && (
        <select className="cond-rhs" value={c.rhs ? "ind" : "num"} aria-label={t("strat.rhs")}
          onChange={(e) => { const n = { ...c }; if (e.target.value === "ind") n.rhs = newOperand("i:price", c.tf ?? 900); else delete n.rhs; onChange(n); }}>
          <option value="num">{t("strat.rhs.num")}</option><option value="ind">{t("strat.rhs.ind")}</option>
        </select>
      )}
      {!series && !within && !c.rhs && <><input className="cond-v" inputMode="decimal" value={String(c.value)} onChange={(e) => onChange({ ...c, value: +e.target.value.replace(",", ".") || 0 })} aria-label={t("strat.value")} /><span className="muted small">{t(`strat.u.${unit}`)}</span></>}
      {!series && c.rhs && <span className="rhs-box">{within && <span className="muted small">{t("strat.sum.of")}</span>}<OperandEditor o={c.rhs} onChange={(o) => onChange({ ...c, rhs: o })} /></span>}
      <label className="param recent">{t("strat.recent")}
        <input inputMode="numeric" value={c.recent ?? 0} onChange={(e) => { const r = Math.min(100, +e.target.value.replace(/\D/g, "") || 0); const n = { ...c }; if (r > 0) n.recent = r; else delete n.recent; onChange(n); }} />
      </label>
      <button type="button" className="ghost small" onClick={onRemove} aria-label={t("strat.remove_cond")}>×</button>
      <p className="cond-help muted small">{fm.group === "own" ? (defOf(c.f)?.description || t("strat.ih.own")) : fm.ind ? t(`strat.ih.${c.f}`) : t(`strat.fh.${c.f}`)}</p>
    </div>
  );
}

function RuleEditor({ rule, onChange, label }: { rule: Rule; onChange: (r: Rule) => void; label: string }) {
  const { t } = useI18n();
  return (
    <fieldset className="rule">
      <legend>{label}
        <select value={rule.mode} onChange={(e) => onChange({ ...rule, mode: e.target.value as "all" | "any" })} aria-label={t("strat.mode")}>
          <option value="all">{t("strat.mode.all")}</option><option value="any">{t("strat.mode.any")}</option>
        </select>
      </legend>
      {rule.conds.map((c, i) => <CondRow key={i} c={c} onChange={(n) => onChange({ ...rule, conds: rule.conds.map((x, k) => (k === i ? n : x)) })} onRemove={() => onChange({ ...rule, conds: rule.conds.filter((_, k) => k !== i) })} />)}
      <button type="button" className="ghost small add-cond" onClick={() => onChange({ ...rule, conds: [...rule.conds, newCond(firstKey(), 900)] })}>+ {t("strat.add_cond")}</button>
    </fieldset>
  );
}

function Equity({ points }: { points: [number, number][] }) {
  if (points.length < 2) return null;
  const xs = points.map((p) => p[0]), ys = points.map((p) => p[1]);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const W = 600, H = 120, sx = (x: number) => ((x - x0) / Math.max(1, x1 - x0)) * W, sy = (y: number) => H - ((y - y0) / Math.max(1e-9, y1 - y0)) * H;
  const d = points.map((p, i) => `${i ? "L" : "M"}${sx(p[0]).toFixed(1)},${sy(p[1]).toFixed(1)}`).join(" ");
  const up = ys[ys.length - 1] >= ys[0];
  return <svg className="equity" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img"><path d={d} fill="none" stroke={up ? "var(--up)" : "var(--down)"} strokeWidth="1.5" vectorEffect="non-scaling-stroke" /></svg>;
}

/** How a strategy enters: market, a limit below the price, or a cloud order; when unfilled entries are cancelled. */
function OrderEditor({ plan, onChange }: { plan: OrderPlan; onChange: (p: OrderPlan) => void }) {
  const { t } = useI18n();
  const numIn = (v: string, lo: number, hi: number, def: number) => { const x = +v.replace(",", "."); return Number.isFinite(x) && v.trim() ? Math.min(hi, Math.max(lo, x)) : def; };
  return (
    <fieldset className="rule order-plan">
      <legend>{t("strat.order")}</legend>
      <div className="row wrap">
        <label>{t("strat.order.type")}
          <select name="order-type" value={plan.type} onChange={(e) => onChange({ ...plan, type: e.target.value as OrderPlan["type"] })}>
            <option value="market">{t("strat.order.market")}</option><option value="limit">{t("strat.order.limit")}</option><option value="cloud">{t("strat.order.cloud")}</option>
          </select>
        </label>
        {plan.type !== "market" && <>
          <label>{t("strat.order.offset")}<input inputMode="decimal" defaultValue={plan.offset_pct} key={`o${plan.offset_pct}`} onBlur={(e) => onChange({ ...plan, offset_pct: numIn(e.target.value, 0, 50, DEFAULT_ORDER.offset_pct) })} /></label>
          {plan.type === "cloud" && <label>{t("strat.order.trigger")}<input inputMode="decimal" defaultValue={plan.trigger_pct} key={`t${plan.trigger_pct}`} onBlur={(e) => onChange({ ...plan, trigger_pct: numIn(e.target.value, 0.01, 50, DEFAULT_ORDER.trigger_pct) })} /></label>}
          <label>{t("strat.order.ttl", { min: MIN_ORDER_LIFE_MIN })}<input inputMode="numeric" name="order-ttl" defaultValue={plan.ttl_min} key={`l${plan.ttl_min}`} onBlur={(e) => onChange({ ...plan, ttl_min: Math.round(numIn(e.target.value, MIN_ORDER_LIFE_MIN, 10_080, DEFAULT_ORDER.ttl_min)) })} /></label>
          <label>{t("strat.order.max_live")}<input inputMode="numeric" defaultValue={plan.max_live} key={`m${plan.max_live}`} onBlur={(e) => onChange({ ...plan, max_live: Math.round(numIn(e.target.value, 1, 100, DEFAULT_ORDER.max_live)) })} /></label>
          <label className="check"><input type="checkbox" checked={plan.cancel_on_lost} onChange={(e) => onChange({ ...plan, cancel_on_lost: e.target.checked })} /> {t("strat.order.lost", { min: MIN_ORDER_LIFE_MIN })}</label>
        </>}
      </div>
      <p className="muted small">{t(`strat.order.help.${plan.type}`)}</p>
    </fieldset>
  );
}

/** «Ручные торги»: the switch, order book clicks and the order grids. */
function ManualPane({ prefs }: { prefs: TradePrefs }) {
  const { t, locale } = useI18n();
  const words = { click: t("hotkeys.mouse.click"), dblclick: t("hotkeys.mouse.dblclick"), rightclick: t("hotkeys.mouse.rightclick") };
  const b = (a: keyof TradePrefs["bindings"]) => bindingLabel(prefs.bindings[a], words);
  const set = (i: number, g: Grid) => prefs.onGrids(prefs.grids.map((x, k) => (k === i ? g : x)));
  const n = (x: number) => x.toLocaleString(locale, { maximumFractionDigits: 2 });
  return (
    <section className="strat-edit manual-pane">
      <label className="check big"><input type="checkbox" name="manual-on" checked={prefs.manualOn} onChange={(e) => prefs.onManualOn(e.target.checked)} /> {t("manual.on")}</label>
      <p className="muted small">{t("manual.on_help")}</p>
      <h3>{t("manual.book")}</h3>
      <ul className="small manual-keys">
        <li><kbd>{b("bookBuy")}</kbd> {t("manual.book_buy")}</li>
        <li><kbd>{b("bookSell")}</kbd> {t("manual.book_sell")}</li>
        <li><kbd>{b("buyLimit")}</kbd> / <kbd>{b("sellLimit")}</kbd> {t("manual.chart_keys")}</li>
        <li><kbd>{b("gridBuy")} + {words.click}</kbd> {t("manual.grid_buy")} · <kbd>{b("gridSell")} + {words.click}</kbd> {t("manual.grid_sell")}</li>
      </ul>
      <p className="muted small">{t("manual.keys_where")}</p>
      <h3>{t("grid.title", { count: prefs.grids.length, max: MAX_GRIDS })}</h3>
      <p className="muted small">{t("grid.help")}</p>
      {prefs.grids.map((g, i) => {
        const preview = gridOrders(g, "buy", 100, prefs.orderSize);
        return (
          <fieldset key={i} className={`rule grid-card ${i === prefs.activeGrid ? "active" : ""}`}>
            <legend>
              <input className="grid-name" value={g.name} placeholder={gridName(g, i, t("grid.default_name"))} aria-label={t("grid.name")} onChange={(e) => set(i, { ...g, name: e.target.value.slice(0, 30) })} />
              {i === prefs.activeGrid ? <span className="chip chip-demo">{t("grid.is_active")}</span> : <button type="button" className="ghost small" onClick={() => prefs.onActiveGrid(i)}>{t("grid.make_active")}</button>}
            </legend>
            <div className="row wrap">
              <label>{t("grid.type")}
                <select value={g.type} onChange={(e) => set(i, { ...g, type: e.target.value as Grid["type"] })}>
                  <option value="equal">{t("grid.type.equal")}</option><option value="cascade">{t("grid.type.cascade")}</option>
                </select>
              </label>
              {g.type === "equal" ? <>
                <label>{t("grid.count")}<input inputMode="numeric" value={g.count} onChange={(e) => set(i, { ...g, count: Math.max(2, Math.min(20, +e.target.value.replace(/\D/g, "") || 2)) })} /></label>
                <label>{t("grid.step")}<input inputMode="decimal" value={g.step} onChange={(e) => set(i, { ...g, step: Math.max(0, +e.target.value.replace(",", ".") || 0) })} /></label>
              </> : (
                <label className="wide">{t("grid.steps")}<input value={g.steps} onChange={(e) => set(i, { ...g, steps: e.target.value.slice(0, 120) })} /></label>
              )}
              <label>{t("grid.first")}<input inputMode="decimal" value={g.first ?? ""} placeholder={t("grid.first_ph")} onChange={(e) => set(i, { ...g, first: e.target.value.trim() ? Math.max(0, +e.target.value.replace(",", ".") || 0) : null })} /></label>
              <label>{t("grid.sizes")}
                <select value={g.grow === 1 ? "equal" : "grow"} onChange={(e) => set(i, { ...g, grow: e.target.value === "equal" ? 1 : 1.5 })}>
                  <option value="equal">{t("grid.sizes.equal")}</option><option value="grow">{t("grid.sizes.grow")}</option>
                </select>
              </label>
              {g.grow !== 1 && <label>{t("grid.grow")}<input inputMode="decimal" value={g.grow} onChange={(e) => set(i, { ...g, grow: Math.max(1.01, Math.min(10, +e.target.value.replace(",", ".") || 1.5)) })} /></label>}
              <label className="check" title={t("grid.cloud_hint")}><input type="checkbox" name="grid-cloud" checked={!!g.cloud} onChange={(e) => set(i, { ...g, cloud: e.target.checked, trigger: g.trigger ?? 1 })} /> ☁ {t("grid.cloud")}</label>
              {g.cloud && <>
                <label>{t("grid.trigger")}<input inputMode="decimal" value={g.trigger ?? 1} onChange={(e) => set(i, { ...g, trigger: Math.max(0.01, Math.min(50, +e.target.value.replace(",", ".") || 1)) })} /></label>
                <label>{t("grid.ttl")}<input inputMode="numeric" value={g.ttl ?? 0} onChange={(e) => set(i, { ...g, ttl: Math.min(10_080, +e.target.value.replace(/\D/g, "") || 0) })} /></label>
              </>}
              {/* the grid's own exits (owner 2026-11-26): TP / SL per order, merging after a spike, trailing TP / SL */}
              <div className="grid-exits">
                <label className="check" title={t("grid.tp_hint")}><input type="checkbox" name="grid-tp-on" checked={gridStops(g).tpOn} onChange={(e) => set(i, { ...g, tpOn: e.target.checked, tp: gridStops(g).tp })} /> TP %</label>
                <input className="pct" name="grid-tp" inputMode="decimal" key={`grid-tp${gridStops(g).tp}`} defaultValue={gridStops(g).tp} onBlur={(e) => set(i, { ...g, tp: Math.max(0.05, Math.min(1000, +e.target.value.replace(",", ".") || 1)) })} />
                <label className="check" title={t("grid.sl_hint")}><input type="checkbox" name="grid-sl-on" checked={gridStops(g).slOn} onChange={(e) => set(i, { ...g, slOn: e.target.checked, sl: gridStops(g).sl })} /> SL %</label>
                <input className="pct" name="grid-sl" inputMode="decimal" key={`grid-sl${gridStops(g).sl}`} defaultValue={gridStops(g).sl} onBlur={(e) => set(i, { ...g, sl: Math.max(0.05, Math.min(99, +e.target.value.replace(",", ".") || 1)) })} />
                <label className="check" title={t("grid.merge_hint")}><input type="checkbox" name="grid-merge" checked={!!g.merge} onChange={(e) => set(i, { ...g, merge: e.target.checked })} /> {t("grid.merge")}</label>
                <label className="check" title={t("grid.ttp_hint")}><input type="checkbox" name="grid-ttp" checked={!!g.ttpOn} onChange={(e) => set(i, { ...g, ttpOn: e.target.checked, ttpAct: g.ttpAct ?? gridStops(g).tp, ttpDist: g.ttpDist ?? 0.3 })} /> {t("grid.ttp")}</label>
                {g.ttpOn && <>
                  <label className="small">{t("grid.from_pct")}<input className="pct" name="grid-ttp-act" inputMode="decimal" key={`grid-ttp-act${g.ttpAct ?? gridStops(g).tp}`} defaultValue={g.ttpAct ?? gridStops(g).tp} onBlur={(e) => set(i, { ...g, ttpAct: Math.max(0.05, Math.min(1000, +e.target.value.replace(",", ".") || 1)) })} /></label>
                  <label className="small">{t("grid.dist_pct")}<input className="pct" name="grid-ttp-dist" inputMode="decimal" key={`grid-ttp-dist${g.ttpDist ?? 0.3}`} defaultValue={g.ttpDist ?? 0.3} onBlur={(e) => set(i, { ...g, ttpDist: Math.max(0.05, Math.min(50, +e.target.value.replace(",", ".") || 0.3)) })} /></label>
                </>}
                <label className="check" title={t("grid.tsl_hint")}><input type="checkbox" name="grid-tsl" checked={!!g.tslOn} onChange={(e) => set(i, { ...g, tslOn: e.target.checked, tslAct: g.tslAct ?? 1, tslDist: g.tslDist ?? 1 })} /> {t("grid.tsl")}</label>
                {g.tslOn && <>
                  <label className="small">{t("grid.from_pct")}<input className="pct" name="grid-tsl-act" inputMode="decimal" key={`grid-tsl-act${g.tslAct ?? 1}`} defaultValue={g.tslAct ?? 1} onBlur={(e) => set(i, { ...g, tslAct: Math.max(0.05, Math.min(1000, +e.target.value.replace(",", ".") || 1)) })} /></label>
                  <label className="small">{t("grid.dist_pct")}<input className="pct" name="grid-tsl-dist" inputMode="decimal" key={`grid-tsl-dist${g.tslDist ?? 1}`} defaultValue={g.tslDist ?? 1} onBlur={(e) => set(i, { ...g, tslDist: Math.max(0.05, Math.min(50, +e.target.value.replace(",", ".") || 1)) })} /></label>
                </>}
              </div>
              {prefs.grids.length > 1 && <button type="button" className="ghost small" onClick={() => { prefs.onGrids(prefs.grids.filter((_, k) => k !== i)); if (prefs.activeGrid >= prefs.grids.length - 1) prefs.onActiveGrid(0); }}>{t("grid.delete")}</button>}
            </div>
            <p className="muted small grid-preview">{t("grid.preview", { orders: preview.length, levels: preview.map((o) => (o.price >= 100 ? "0 %" : `−${n(100 - o.price)} %`)).join(", "), sizes: preview.map((o) => n(o.quote)).join(", "), total: n(preview.reduce((a, o) => a + o.quote, 0)) })}</p>
          </fieldset>
        );
      })}
      {prefs.grids.length < MAX_GRIDS && <button type="button" className="ghost small add-grid" onClick={() => prefs.onGrids([...prefs.grids, { name: "", type: "equal", count: 5, step: 1, steps: "1, 3, 7, 15", first: null, grow: 1 }])}>+ {t("grid.add")}</button>}
    </section>
  );
}

export function StrategiesDialog({ onClose, product, incs, timeZone, prefs, runtime, onAlgoStart, onAlgoStop, market, products }: Props) {
  // market-analysis filters for «Пары: из фильтра» (read without starting the scanner)
  const [scanFilters, setScanFilters] = useState<{ id: string; name: string }[]>([]);
  useEffect(() => { invoke<string>("scan_table").then((r) => setScanFilters((JSON.parse(r) as { filters?: { id: string; name: string }[] }).filters ?? [])).catch(() => undefined); }, []);
  const { t, locale } = useI18n();
  // «ИИ» = the AI autopilot on / off (the same switch as in «Алгоритмы ИИ»)
  const [autoOn, setAutoOn] = useState(false);
  useEffect(() => { const rd = () => invoke<string>("ai_autopilot_get").then((r) => setAutoOn((JSON.parse(r) as { on: boolean }).on)).catch(() => undefined); void rd(); const id = setInterval(rd, 2_000); return () => clearInterval(id); }, []);
  void market; void products;
  // every saved strategy: candle (builder) and tick
  const [all, setAll] = useState<(StrategyDoc | TickDoc)[]>([]);
  const saved = all.filter((x): x is StrategyDoc => !isTick(x));
  const savedTick = (id: string) => all.find((x): x is TickDoc => isTick(x) && x.id === id);
  const [doc, setDoc] = useState<StrategyDoc>(() => freshDoc(t("strat.new_name")));
  // edited copies of tick strategies (unsaved changes are marked **)
  const [drafts, setDrafts] = useState<Record<string, TickDoc>>({});
  const [layout, setLayout] = useState<Layout>({ folders: [], items: {} });
  const [layoutDirty, setLayoutDirty] = useState(false);
  const [sel, setSel] = useState<Key[]>([]);
  const [anchor, setAnchor] = useState<Key | null>(null);
  const [filter, setFilter] = useState("");
  const [hint, setHint] = useState("");
  // «Набор ИИ» (owner 2026-11-28): the built-in AI test set, installed from here — the first click arms, the second writes
  const [aiArm, setAiArm] = useState(false);
  const [locks, setLocks] = useState({ all: true, none: true, del: true });
  const [clip, setClip] = useState<Key[]>([]);
  const [menu, setMenu] = useState<{ x: number; y: number; key: Key } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [folderSure, setFolderSure] = useState(false);
  const [adding, setAdding] = useState(false);
  const [changes, setChanges] = useState<string[] | null>(null);
  const [slots, setSlots] = useState<TickSlot[]>([]);
  const [diag, setDiag] = useState<Record<string, TickDiag>>({});
  const drag = useRef<Key[] | null>(null);
  // the indicator library: the builder lists it, saving a strategy copies the used definitions into it
  const [library, setLibrary] = useState<IndicatorItem[]>([]);
  const reloadLibrary = () => indicatorApi.list().then((xs) => { registerDefs(xs.map((x) => x.def)); setLibrary(xs); }).catch(() => setLibrary([]));
  useEffect(() => { void reloadLibrary(); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [pair, setPair] = useState(product);
  const [source, setSource] = useState<"candles" | "recording">("candles");
  const [period, setPeriod] = useState(1);
  const [days, setDays] = useState<RecordedDay[]>([]);
  const [day, setDay] = useState("");
  const [running, setRunning] = useState(false);
  const [tab, setTab] = useState<"manual" | "algo" | "ind" | "ai">("algo");
  const itemOf = (id: string) => prefs.algoItems.find((x) => x[0] === id);
  const enabledPair = (id: string) => itemOf(id)?.[1];
  const setRole = (id: string, role: "off" | AlgoMode, pair: string) => prefs.onAlgoItems(role === "off" ? prefs.algoItems.filter((x) => x[0] !== id) : [...prefs.algoItems.filter((x) => x[0] !== id), [id, pair, role]]);
  const rtItem = (id: string) => runtime?.items.find((x) => x.id === id);
  const runCount = runnable(prefs.algoItems, prefs.algoOn, prefs.manualOn).length + prefs.tickItems.length;
  const pairFor = (id: string) => (id === doc.id ? pair : product);
  const [result, setResult] = useState<BacktestResult | null>(null);
  // simulation of an enabled strategy on its pair (7 days of 5-minute candles), shown when it is picked
  const [sim, setSim] = useState<BacktestResult | null>(null);
  const [simBusy, setSimBusy] = useState(false);
  const simItem = saved.some((s) => s.id === doc.id) ? itemOf(doc.id) : undefined;
  const simKey = simItem ? `${doc.id}|${simItem[1]}` : "";
  useEffect(() => {
    setSim(null);
    if (!simItem) return;
    const inc = incs(simItem[1]) ?? { base: "0.00000001", quote: "0.01" };
    setSimBusy(true);
    strategyApi.backtest({ doc: withDefs(doc), product: simItem[1], source: "candles", days: 7, intervalS: 300, baseInc: inc.base, quoteInc: inc.quote, contract: "contract" in inc ? inc.contract : undefined, offsetMin: Math.round(tzOffsetMs(Date.now(), timeZone) / 60_000) })
      .then(setSim).catch(() => setSim(null)).finally(() => setSimBusy(false));
  }, [simKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const simLabels = useMemo(() => ({ buy: t("sim.buy"), sell: t("sim.sell"), tp: "TP", sl: "SL", exit: t("sim.exit") }), [t]);
  const [ranOn, setRanOn] = useState("");
  const reload = () => Promise.all([strategyApi.listAll(), layoutApi.get()]).then(([xs, raw]) => {
    for (const x of xs) if (!isTick(x)) registerDefs(x.indicators, false);
    setAll(xs);
    setLayout(normLayout(raw, xs.map((x) => x.id)));
    // enabled strategies whose files are gone (deleted, or no longer load) are switched off
    const ids = new Set(xs.map((x) => x.id));
    if (prefs.algoItems.some((x) => !ids.has(x[0]))) prefs.onAlgoItems(prefs.algoItems.filter((x) => ids.has(x[0])));
    if (prefs.tickItems.some((x) => !ids.has(x))) prefs.onTickItems(prefs.tickItems.filter((x) => ids.has(x)));
  }).catch(() => setAll([]));
  useEffect(() => { void reload(); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const installAiSet = () => {
    if (!aiArm) { setAiArm(true); setHint(t("tree.ai_set.hint")); setTimeout(() => setAiArm(false), 6_000); return; }
    setAiArm(false);
    invoke<string>("ai_presets_install").then((r) => {
      const x = JSON.parse(r) as { strategies: number; changed: number; filters: number; retired?: number; retire?: string[] };
      setHint(t("tree.ai_set.done", { n: x.strategies, changed: x.changed, f: x.filters, r: x.retired ?? 0 }));
      // retired strategies are switched off
      const gone = new Set(x.retire ?? []);
      if (prefs.tickItems.some((id) => gone.has(id))) prefs.onTickItems(prefs.tickItems.filter((id) => !gone.has(id)));
      // the set goes into folders by market regime and horizon
      void Promise.all([strategyApi.listAll(), layoutApi.get()]).then(([xs, raw]) => {
        const l = aiFolders(normLayout(raw, xs.map((y) => y.id)), Object.fromEntries(xs.map((y) => [y.id, y.name])));
        return layoutApi.set(l);
      }).catch(() => undefined).then(() => reload());
      invoke<string>("scan_table").then((r2) => setScanFilters((JSON.parse(r2) as { filters?: { id: string; name: string }[] }).filters ?? [])).catch(() => undefined);
    }).catch((e) => setHint(String(e)));
  };
  useEffect(() => { replayApi.days().then((d) => setDays(d)).catch(() => setDays([])); }, []);
  // what the running tick strategies wait for
  useEffect(() => {
    const pull = () => { ticksApi.status().then((s) => { setSlots(s.slots); setDiag(s.diag ?? {}); }).catch(() => undefined); };
    pull();
    const id = setInterval(pull, 2000);
    return () => clearInterval(id);
  }, []);
  const pairDays = useMemo(() => days.filter((d) => d.product === pair), [days, pair]);
  useEffect(() => { setDay(pairDays[0]?.day ?? ""); }, [pairDays]);

  // ---- the tree
  const nameOf = (id: string) => { const x = drafts[id] ?? all.find((y) => y.id === id) ?? (doc.id === id ? doc : undefined); return x ? x.name || x.id : id; };
  const typeOf = (id: string) => { const x = drafts[id] ?? all.find((y) => y.id === id); return x && isTick(x) ? x.type : "candle"; };
  const isOn = (id: string) => (typeOf(id) === "candle" ? !!itemOf(id) : prefs.tickItems.includes(id));
  const isRunning = (id: string) => !!runtime?.on && isOn(id) && (typeOf(id) === "candle" ? !!rtItem(id) : slots.some((s) => s.id === id));
  const show = (id: string) => !filter.trim() || nameOf(id).toLowerCase().includes(filter.trim().toLowerCase());
  const rows = flatten(layout, filter.trim() ? show : undefined);
  const editLayout = (l: Layout) => { setLayout(l); setLayoutDirty(true); };
  const folderName = (id: string) => layout.folders.find((f) => f.id === id)?.name ?? "";
  const counts = (fid: string) => { const ids = strategiesIn(layout, fid); return `[${ids.filter(isRunning).length}/${ids.length}]`; };
  const setOn = (ids: string[], on: boolean) => {
    const ticks = ids.filter((id) => typeOf(id) !== "candle" && savedTick(id));
    const candles = ids.filter((id) => typeOf(id) === "candle" && saved.some((s) => s.id === id));
    const nt = on ? [...new Set([...prefs.tickItems, ...ticks])] : prefs.tickItems.filter((x) => !ticks.includes(x));
    if (nt.join() !== prefs.tickItems.join()) prefs.onTickItems(nt.slice(0, 400));
    let items = prefs.algoItems.filter((x) => !candles.includes(x[0]));
    if (on) items = [...items, ...candles.map((id) => [id, itemOf(id)?.[1] ?? pairFor(id), itemOf(id)?.[2] ?? "trade"] as AlgoItem)].slice(0, 20);
    if (JSON.stringify(items) !== JSON.stringify(prefs.algoItems)) prefs.onAlgoItems(items);
  };
  const selIds = sel.filter((k) => k.startsWith("s:")).map((k) => k.slice(2));
  const selTicks = selIds.map((id) => drafts[id] ?? savedTick(id)).filter((x): x is TickDoc => !!x);
  const sameType = selTicks.length === selIds.length && selTicks.length > 0 && selTicks.every((x) => x.type === selTicks[0].type);
  const oneCandle = selIds.length === 1 && typeOf(selIds[0]) === "candle";
  const pick = (d: StrategyDoc) => { registerDefs(d.indicators, false); setDoc(clone(d)); setResult(null); setMsg(null); };
  const click = (key: Key, e: { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }) => {
    setMenu(null);
    let next: Key[];
    if (e.shiftKey && anchor) next = range(rows, anchor, key);
    else if (e.ctrlKey || e.metaKey) next = sel.includes(key) ? sel.filter((k) => k !== key) : [...sel, key];
    else next = [key];
    setSel(next);
    if (!e.shiftKey) setAnchor(key);
    const ids = next.filter((k) => k.startsWith("s:")).map((k) => k.slice(2));
    if (ids.length === 1 && typeOf(ids[0]) === "candle") { const d = saved.find((s) => s.id === ids[0]); if (d && d.id !== doc.id) pick(d); }
  };
  const targetFolder = () => { const k = sel[0]; if (!k) return ROOT; if (k.startsWith("f:")) return k.slice(2); return layout.items[k.slice(2)]?.folder ?? ROOT; };
  const arrows = (how: "top" | "up" | "down" | "bottom") => { if (sel[0]) editLayout(move(layout, sel[0], how)); };

  // ---- editing tick strategies
  const setTick = (key: string, v: TickVal) => {
    const p = paramByKey(key);
    if (!p) return;
    const val = clampVal(p, v);
    setDrafts((ds) => { const n = { ...ds }; for (const d of selTicks) n[d.id] = { ...d, p: { ...d.p, [key]: val } }; return n; });
  };
  const setTickMeta = (k: "name" | "description", v: string) => { const d = selTicks[0]; if (d) setDrafts((ds) => ({ ...ds, [d.id]: { ...d, [k]: v } })); };
  const err = (e: unknown) => setMsg({ ok: false, text: typeof e === "string" ? (t(`strat.err.${e}`) !== `strat.err.${e}` ? t(`strat.err.${e}`) : e) : t("strat.err.unknown") });
  const stamp = () => new Date().toLocaleString(locale, { timeZone });

  // ---- management buttons
  const add = (type: string) => {
    setAdding(false);
    const folder = targetFolder();
    const base = type === "candle" ? t("strat.new_name") : `${t(`tick.type.${type}`)}`;
    let n = 1; let id = makeId(`${type}-${n}`);
    while (all.some((x) => x.id === id) || drafts[id]) { n++; id = makeId(`${type}-${n}`); }
    if (type === "candle") {
      const d = { ...freshDoc(base), id };
      setDoc(d); setResult(null);
      editLayout(addItem(layout, id, folder));
      setAll((xs) => [...xs, d]);
    } else {
      const d = newTick(type, id, `${base} ${n}`);
      setDrafts((ds) => ({ ...ds, [id]: d }));
      editLayout(addItem(layout, id, folder));
    }
    setSel([`s:${id}`]); setAnchor(`s:${id}`);
    setMsg({ ok: true, text: t("tree.added") });
  };
  const copy = () => { setClip(sel); setMsg({ ok: true, text: t("tree.copied", { n: sel.length }) }); };
  const paste = () => {
    if (clip.length === 0) return;
    let l = layout;
    const nd: Record<string, TickDoc> = {};
    const newCandles: StrategyDoc[] = [];
    const used = new Set([...all.map((x) => x.id), ...Object.keys(drafts)]);
    const freeId = (b: string) => { let k = 1; let id = makeId(`${b}-copy`); while (used.has(id)) { k++; id = makeId(`${b}-copy${k}`); } used.add(id); return id; };
    const copyOne = (id: string, folder: string) => {
      const x = drafts[id] ?? all.find((y) => y.id === id);
      if (!x) return;
      const nid = freeId(id);
      const name = `${x.name || x.id} (${t("tree.copy")})`;
      if (isTick(x)) nd[nid] = { ...normTick(x), id: nid, name };
      else newCandles.push({ ...clone(x), id: nid, name });
      l = addItem(l, nid, folder);
    };
    const copyFolder = (fid: string, into: string) => {
      const f = l.folders.find((x) => x.id === fid);
      if (!f) return;
      const [l2, nf] = newFolder(l, into, `${f.name} (${t("tree.copy")})`);
      l = l2;
      for (const k of children(layout, fid)) { if (k.startsWith("s:")) copyOne(k.slice(2), nf); else copyFolder(k.slice(2), nf); }
    };
    const into = targetFolder();
    for (const k of clip) { if (k.startsWith("s:")) copyOne(k.slice(2), into); else copyFolder(k.slice(2), into); }
    setDrafts((ds) => ({ ...ds, ...nd }));
    if (newCandles.length) { setAll((xs) => [...xs, ...newCandles]); if (newCandles.length === 1) setDoc(newCandles[0]); }
    editLayout(l);
    setMsg({ ok: true, text: t("tree.pasted") });
  };
  const remove = () => {
    if (locks.del) { setMsg({ ok: false, text: t("tree.locked") }); return; }
    const ids = selIds;
    const blocked = ids.filter(isOn);
    if (blocked.length) { setMsg({ ok: false, text: t("tree.delete_on", { names: blocked.map(nameOf).join(", ") }) }); return; }
    let l = layout;
    for (const k of sel.filter((x) => x.startsWith("f:"))) {
      if (strategiesIn(l, k.slice(2)).some(isOn)) { setMsg({ ok: false, text: t("tree.delete_on", { names: folderName(k.slice(2)) }) }); return; }
      l = deleteFolder(l, k.slice(2));
    }
    Promise.all(ids.filter((id) => all.some((x) => x.id === id)).map((id) => strategyApi.remove(id))).then(() => {
      for (const id of ids) l = removeItem(l, id);
      setDrafts((ds) => { const n = { ...ds }; for (const id of ids) delete n[id]; return n; });
      setAll((xs) => xs.filter((x) => !ids.includes(x.id)));
      setSel([]); setLayout(l); setLayoutDirty(false);
      void layoutApi.set(l);
      void layoutApi.log(ids.map((id) => `${stamp()} · ${nameOf(id)} · deleted`));
      setMsg({ ok: true, text: t("strat.deleted") });
      setLocks((x) => ({ ...x, del: true }));
    }).catch(err);
  };
  /** Save every changed tick strategy, the picked candle strategy and the tree. */
  const saveAll = (): Promise<boolean> => {
    const dirty = Object.values(drafts).filter((d) => !savedTick(d.id) || changedKeys(d, savedTick(d.id)).length > 0);
    for (const d of dirty) {
      const bad = tickProblems(d);
      if (bad.length) { setMsg({ ok: false, text: `${d.name}: ${bad.map((b) => t(`tick.bad.${b}`)).join("; ")}` }); return Promise.resolve(false); }
    }
    const lines = dirty.flatMap((d) => changeLines(d, savedTick(d.id), stamp()));
    const jobs: Promise<unknown>[] = dirty.map((d) => strategyApi.saveTick(d));
    const candleDirty = oneCandle && selIds[0] === doc.id;
    if (candleDirty) jobs.push(strategyApi.save(withDefs({ ...doc, id: doc.id || makeId(doc.name), name: doc.name.trim() || doc.id })));
    return Promise.all(jobs).then(() => layoutApi.set(layout)).then(() => {
      if (lines.length) void layoutApi.log(lines);
      setDrafts({}); setLayoutDirty(false);
      setMsg({ ok: true, text: t("strat.saved") });
      // running strategies pick up the saved versions
      void ticksApi.configure(prefs.tickItems, prefs.algoOn);
      const items = runnable(prefs.algoItems, prefs.algoOn, prefs.manualOn);
      if (candleDirty && enabledPair(doc.id)) void runtimeApi.configure(items.filter((x) => x[0] !== doc.id), prefs.manualOn).then(() => runtimeApi.configure(items, prefs.manualOn));
      return reload().then(() => true);
    }).catch((e) => { err(e); return false; });
  };
  const startChecked = () => { void ticksApi.configure(prefs.tickItems, prefs.algoOn).then(() => onAlgoStart()); };
  const selectAll = () => { if (locks.all) { setMsg({ ok: false, text: t("tree.locked") }); return; } setOn(Object.keys(layout.items), true); setLocks((x) => ({ ...x, all: true })); };
  const deselect = () => { if (locks.none) { setMsg({ ok: false, text: t("tree.locked") }); return; } setOn(Object.keys(layout.items), false); setLocks((x) => ({ ...x, none: true })); };

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape") { if (menu) setMenu(null); else onClose(); return; }
      const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement;
      if (typing || tab !== "algo") return;
      if ((e.ctrlKey || e.metaKey) && e.code === "KeyC") { e.preventDefault(); copy(); }
      if ((e.ctrlKey || e.metaKey) && e.code === "KeyV") { e.preventDefault(); paste(); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  });

  const run = () => {
    const inc = incs(pair);
    if (!inc) { setMsg({ ok: false, text: t("strat.err.bad_product") }); return; }
    const [pd, iv] = CANDLE_PERIODS[period];
    setRunning(true); setResult(null); setMsg(null);
    setRanOn(source === "candles" ? `${t("strat.source.candles")} · ${t("strat.period_opt", { days: pd, tf: t(`chart.tf.${iv}`) })}` : `${t("strat.source.recording")} · ${day}`);
    strategyApi.backtest({ doc: withDefs({ ...doc, id: doc.id || makeId(doc.name) }), product: pair, source, day: source === "recording" ? day : undefined, days: pd, intervalS: iv,
      baseInc: inc.base, quoteInc: inc.quote, contract: "contract" in inc ? inc.contract : undefined, offsetMin: Math.round(tzOffsetMs(Date.now(), timeZone) / 60_000) })
      .then(setResult).catch(err).finally(() => setRunning(false));
  };
  const dt = (ms: number) => new Date(ms).toLocaleString(locale, { timeZone, day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const num = (x: number, d = 2) => x.toLocaleString(locale, { maximumFractionDigits: d, minimumFractionDigits: d });
  const quote = pair.split("-")[1] ?? "USD";
  const feeWarn = doc.tp_pct !== null && doc.tp_pct <= 1.8;
  const typeLabel = (id: string) => (typeOf(id) === "candle" ? t("tree.type.candle") : t(`tick.type.${typeOf(id)}`));
  const title = selIds.length === 0 ? (sel.length === 1 ? folderName(sel[0].slice(2)) : t("tree.none")) : selIds.length === 1 ? `${nameOf(selIds[0])} (${typeLabel(selIds[0])})` : t("tree.multi", { n: selIds.length });
  const unsaved = layoutDirty || Object.values(drafts).some((d) => !savedTick(d.id) || changedKeys(d, savedTick(d.id)).length > 0);
  const others = all.filter((x) => !selIds.includes(x.id)).map((x) => ({ id: x.id, name: x.name }));
  const lockBtn = (k: "all" | "none" | "del") => <button type="button" className={`ghost small lock ${locks[k] ? "" : "open"}`} title={t(locks[k] ? "tree.unlock" : "tree.lock_again")} onClick={() => setLocks((x) => ({ ...x, [k]: !x[k] }))}>{locks[k] ? "🔒" : "🔓"}</button>;

  const candleEditor = (
    <section className="strat-edit">
      <div className="row wrap">
        <label>{t("strat.role")}
          <select className="strat-role" value={itemOf(doc.id)?.[2] ?? "off"} title={t("strat.role_hint")} disabled={!saved.some((s) => s.id === doc.id)} onChange={(e) => setRole(doc.id, e.target.value as "off" | AlgoMode, itemOf(doc.id)?.[1] ?? pairFor(doc.id))}>
            <option value="off">—</option><option value="trade">⚙ {t("strat.role.trade")}</option><option value="signal">🔔 {t("strat.role.signal")}</option>
          </select>
        </label>
        {itemOf(doc.id) && <span className="muted small mono">{itemOf(doc.id)?.[1]}</span>}
        <label>{t("strat.side")}
          <select name="strat-side" value={doc.side ?? "long"} onChange={(e) => setDoc({ ...doc, side: e.target.value as "long" | "short" })} title={t("strat.side_hint")}>
            <option value="long">▲ {t("strat.side.long")}</option><option value="short">▼ {t("strat.side.short")}</option>
          </select>
        </label>
        <label>{t("strat.name")}<input name="strat-name" value={doc.name} onChange={(e) => setDoc({ ...doc, name: e.target.value })} /></label>
        <span className="muted small mono">id: {doc.id || "—"}</span>
      </div>
      <label className="desc">{t("strat.description")}
        <textarea name="strat-desc" rows={4} value={doc.description ?? ""} placeholder={t("strat.description_ph")} onChange={(e) => setDoc({ ...doc, description: e.target.value.slice(0, 4000) })} />
      </label>
      <div className="strat-summary" role="note">
        <b>{t("strat.summary")}</b>
        <ul>{describe(doc, t, locale, quote).map((line, i) => <li key={i}>{line}</li>)}</ul>
      </div>
      {simItem && (
        <div className="sim-box">
          <b>{t("sim.title", { pair: simItem[1] })}</b>
          {simBusy && <p className="muted small">{t("strat.running")}</p>}
          {sim && sim.bars && sim.bars.length > 0 && <>
            <SimChart bars={sim.bars} trades={sim.list} timeZone={timeZone} labels={simLabels} />
            <p className="muted small">{t("sim.legend", { trades: sim.trades, net: `${sim.net >= 0 ? "+" : ""}${num(sim.net)} ${simItem[1].split("-")[1] ?? ""}` })}</p>
          </>}
          {sim && sim.trades === 0 && <p className="muted small">{t("sim.none")}</p>}
        </div>
      )}
      <RuleEditor label={t("strat.entry")} rule={doc.entry} onChange={(entry) => setDoc({ ...doc, entry })} />
      <RuleEditor label={t("strat.exit")} rule={doc.exit} onChange={(exit) => setDoc({ ...doc, exit })} />
      <div className="row wrap strat-money">
        <label>{t("strat.size", { quote })}<input inputMode="decimal" value={doc.size_quote} onChange={(e) => setDoc({ ...doc, size_quote: e.target.value.replace(",", ".") })} /></label>
        <label>TP %<input inputMode="decimal" value={doc.tp_pct ?? ""} placeholder="—" onChange={(e) => setDoc({ ...doc, tp_pct: e.target.value.trim() ? +e.target.value.replace(",", ".") : null })} /></label>
        <label>SL %<input inputMode="decimal" value={doc.sl_pct ?? ""} placeholder="—" onChange={(e) => setDoc({ ...doc, sl_pct: e.target.value.trim() ? +e.target.value.replace(",", ".") : null })} /></label>
        <label>{t("strat.max_positions")}<input inputMode="numeric" value={doc.max_positions} onChange={(e) => setDoc({ ...doc, max_positions: Math.max(1, +e.target.value.replace(/\D/g, "") || 1) })} /></label>
        <label>{t("strat.cooldown")}<input inputMode="numeric" value={doc.cooldown_s} onChange={(e) => setDoc({ ...doc, cooldown_s: +e.target.value.replace(/\D/g, "") || 0 })} /></label>
        <label className="check"><input type="checkbox" checked={doc.hours !== null} onChange={(e) => setDoc({ ...doc, hours: e.target.checked ? { from: 9, to: 17 } : null })} /> {t("strat.hours")}</label>
        {doc.hours && <>
          <input className="hour" inputMode="numeric" value={doc.hours.from} aria-label={t("strat.hours_from")} onChange={(e) => setDoc({ ...doc, hours: { from: Math.min(23, +e.target.value.replace(/\D/g, "") || 0), to: doc.hours?.to ?? 24 } })} />–
          <input className="hour" inputMode="numeric" value={doc.hours.to} aria-label={t("strat.hours_to")} onChange={(e) => setDoc({ ...doc, hours: { from: doc.hours?.from ?? 0, to: Math.max(1, Math.min(24, +e.target.value.replace(/\D/g, "") || 24)) } })} />
        </>}
      </div>
      <OrderEditor plan={orderOf(doc)} onChange={(order) => setDoc({ ...doc, order })} />
      {feeWarn && <p className="small warn-text">{t("strat.fee_warn")}</p>}

      <h3>{t("strat.test")}</h3>
      <div className="row wrap strat-test">
        <label>{t("strat.pair")}<input name="bt-pair" value={pair} onChange={(e) => setPair(e.target.value.toUpperCase().trim())} /></label>
        <label>{t("strat.source")}
          <select name="bt-source" value={source} onChange={(e) => setSource(e.target.value as "candles" | "recording")}>
            <option value="candles">{t("strat.source.candles")}</option><option value="recording">{t("strat.source.recording")}</option>
          </select>
        </label>
        {source === "candles" ? (
          <label>{t("strat.period")}
            <select name="bt-period" value={period} onChange={(e) => setPeriod(+e.target.value)}>
              {CANDLE_PERIODS.map(([d, s], i) => <option key={i} value={i}>{t("strat.period_opt", { days: d, tf: t(`chart.tf.${s}`) })}</option>)}
            </select>
          </label>
        ) : (
          <label>{t("strat.day")}
            <select name="bt-day" value={day} onChange={(e) => setDay(e.target.value)}>
              {pairDays.length === 0 && <option value="">{t("strat.no_days")}</option>}
              {pairDays.map((d) => <option key={d.day} value={d.day}>{d.day}{d.book_bytes > 0 ? "" : ` · ${t("replay.no_book")}`}</option>)}
            </select>
          </label>
        )}
        <button type="button" className="primary run-test" onClick={run} disabled={running || (source === "recording" && !day)}>{running ? t("strat.running") : `▶ ${t("strat.run")}`}</button>
      </div>
      {result && (
        <div className="bt-result">
          {result.missing.length > 0 && <p className="small warn-text">{t("strat.missing", { what: result.missing.map((m) => t(`strat.missing.${m}`)).join(", ") })}</p>}
          <div className="bt-tiles">
            <div><b className={result.net >= 0 ? "up" : "down"}>{result.net >= 0 ? "+" : ""}{num(result.net)} {quote}</b><span>{t("strat.r.net")} ({result.net >= 0 ? "+" : ""}{num(result.net_pct)} %)</span></div>
            <div><b>{result.trades}</b><span>{t("strat.r.trades")}</span></div>
            <div><b>{num(result.win_rate, 0)} %</b><span>{t("strat.r.win_rate")}</span></div>
            <div><b>{result.profit_factor === null ? "—" : num(result.profit_factor)}</b><span>{t("strat.r.pf")}</span></div>
            <div><b className="down">{num(result.max_drawdown_pct)} %</b><span>{t("strat.r.dd")}</span></div>
            <div><b>{result.signals}</b><span>{t("strat.r.signals")}</span></div>
          </div>
          <p className="muted small">{t("strat.r.period", { source: ranOn, from: dt(result.from), to: dt(result.to) })} · {t("strat.r.fees")}</p>
          <Equity points={result.equity} />
          {result.bars && result.bars.length > 0 && <SimChart bars={result.bars} trades={result.list} timeZone={timeZone} labels={simLabels} />}
          {result.list.length > 0 && (
            <div className="bt-trades"><table className="tbl">
              <thead><tr><th>#</th><th>{t("strat.r.opened")}</th><th>{t("strat.r.closed")}</th><th className="r">{t("strat.r.entry")}</th><th className="r">{t("strat.r.exit")}</th><th className="r">P&amp;L</th><th>{t("strat.r.reason")}</th></tr></thead>
              <tbody>{result.list.slice(-200).reverse().map((x) => (
                <tr key={`${x.position}-${x.closed}`}><td>{x.position}</td><td>{dt(x.opened)}</td><td>{dt(x.closed)}</td>
                  <td className="r">{x.entry}</td><td className="r">{x.exit}</td><td className={`r ${x.pnl >= 0 ? "up" : "down"}`}>{num(x.pnl)}</td><td>{t(`strat.reason.${x.reason}`)}</td></tr>
              ))}</tbody>
            </table></div>
          )}
        </div>
      )}
    </section>
  );

  const treeRow = (r: ReturnType<typeof flatten>[number]) => {
    const on = sel.includes(r.key);
    const common = {
      key: r.key, draggable: true, style: { paddingLeft: 6 + r.depth * 16 },
      onClick: (e: RMouseEvent) => click(r.key, e),
      onContextMenu: (e: RMouseEvent) => { e.preventDefault(); if (!sel.includes(r.key)) click(r.key, { ctrlKey: false, metaKey: false, shiftKey: false }); setMenu({ x: e.clientX, y: e.clientY, key: r.key }); setFolderSure(false); },
      onDragStart: () => { drag.current = sel.includes(r.key) ? sel : [r.key]; },
    };
    if (r.kind === "folder") {
      const f = layout.folders.find((x) => x.id === r.id);
      const ids = strategiesIn(layout, r.id);
      const checked = ids.length > 0 && ids.every(isOn);
      return (
        <div {...common} className={`tree-row folder ${on ? "sel" : ""}`} onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); if (drag.current) editLayout(moveTo(layout, drag.current, r.id)); drag.current = null; }}
          onDoubleClick={() => setRenaming(r.id)}>
          <input type="checkbox" checked={checked} ref={(el) => { if (el) el.indeterminate = !checked && ids.some(isOn); }} onClick={(e) => e.stopPropagation()} onChange={(e) => setOn(ids, e.target.checked)} aria-label={t("tree.check")} />
          <button type="button" className="ghost small twist" onClick={(e) => { e.stopPropagation(); editLayout(toggleFolder(layout, r.id)); }}>{f?.open || filter ? "▾" : "▸"}</button>
          {renaming === r.id
            ? <input className="tree-rename" autoFocus defaultValue={f?.name} onClick={(e) => e.stopPropagation()} onBlur={(e) => { editLayout(renameFolder(layout, r.id, e.target.value.trim() || (f?.name ?? ""))); setRenaming(null); }}
                onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); if (e.key === "Escape") setRenaming(null); }} />
            : <span className="tree-name">📁 {f?.name}</span>}
          <span className="muted small mono">{counts(r.id)}</span>
        </div>
      );
    }
    const num = layout.items[r.id]?.num;
    const dirty = !!drafts[r.id] && (!savedTick(r.id) || changedKeys(drafts[r.id], savedTick(r.id)).length > 0);
    return (
      <div {...common} className={`tree-row strategy ${on ? "sel" : ""}`}>
        <input type="checkbox" name={`on-${r.id}`} checked={isOn(r.id)} disabled={!all.some((x) => x.id === r.id)} onClick={(e) => e.stopPropagation()} onChange={(e) => setOn([r.id], e.target.checked)} aria-label={t("tree.check")} />
        <span className={`bulb ${isRunning(r.id) ? "lit" : ""}`} title={t(isRunning(r.id) ? "tree.running" : "tree.not_running")}>{isRunning(r.id) ? "💡" : ""}</span>
        <span className="muted small mono">#{num}</span>
        <span className="tree-name" title={nameOf(r.id)}>{nameOf(r.id)}{dirty ? " **" : ""}</span>
        <span className="muted small tree-type">{typeLabel(r.id)}</span>
        {runtime?.on && isOn(r.id) && diag[r.id] && diagBadge(diag[r.id])}
      </div>
    );
  };

  /** Why a running strategy does not trade (owner 2026-11-29): pairs passing its filters now / pairs it may trade,
   * signals and orders since start. 0 passing pairs = the filters hold it back. */
  function diagBadge(d: TickDiag) {
    const dead = d.pass === 0;
    return <span className={`diag-badge mono xs ${dead ? "bad" : d.ord > 0 ? "ok" : ""}`} title={t("tree.diag.hint", { pass: d.pass, cand: d.cand, sig: d.sig, ord: d.ord })}>
      {dead ? t("tree.diag.dead", { cand: d.cand }) : t("tree.diag.short", { pass: d.pass, sig: d.sig, ord: d.ord })}</span>;
  }

  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal strategies" role="dialog" aria-modal="true" aria-label={t("strat.title")} onClick={() => setMenu(null)}>
        <div className="modal-head strat-head">
          <h2>{t("strat.title")}</h2>
          <div className="strat-tabs" role="tablist">
            {(["manual", "algo", "ind", "ai"] as const).map((x) => <button key={x} type="button" role="tab" aria-selected={tab === x} className={tab === x ? "on" : ""} onClick={() => setTab(x)}>{t(`strat.tab.${x}`)}</button>)}
          </div>
          <div className="strat-switches">
            <label className="check"><input type="checkbox" name="sw-manual" checked={prefs.manualOn} onChange={(e) => prefs.onManualOn(e.target.checked)} /> {t("strat.switch.manual")}</label>
            <label className="check"><input type="checkbox" name="sw-algo" checked={prefs.algoOn} onChange={(e) => prefs.onAlgoOn(e.target.checked)} /> {t("strat.switch.algo")}</label>
            <label className="check" title={t("ai.auto.hint")}><input type="checkbox" name="sw-ai" checked={autoOn} onChange={(e) => { const on = e.target.checked; invoke<string>("ai_autopilot_set", { on, everyMin: null, task: null }).then((r) => setAutoOn((JSON.parse(r) as { on: boolean }).on)).catch(() => undefined); }} /> {t("strat.switch.ai")}</label>
            {runtime?.on
              ? <button type="button" className="algo-btn on" onClick={onAlgoStop}>■ {t("algo.stop")}</button>
              : <button type="button" className="algo-btn" onClick={onAlgoStart} disabled={runCount === 0} title={runCount ? t("algo.start_hint") : t("algo.enable_first")}>▶ {t("algo.start")}{runCount ? ` (${runCount})` : ""}</button>}
          </div>
          <button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button>
        </div>
        {tab === "manual" && <div className="strat-body"><ManualPane prefs={prefs} /></div>}
        {tab === "ind" && <div className="strat-body"><IndicatorsPane items={library} onChanged={() => void reloadLibrary()} product={product} incs={incs} timeZone={timeZone} /></div>}
        {tab === "ai" && <div className="strat-body"><AiPane timeZone={timeZone} /></div>}
        {tab === "algo" && <>
          <div className="tree-top">
            <button type="button" className="ghost small tree-help" onClick={() => setHint(t("tree.help"))} onMouseEnter={() => setHint(t("tree.help"))}>?</button>
            <input className="tree-filter" name="tree-filter" placeholder={t("tree.filter")} value={filter} onChange={(e) => setFilter(e.target.value)} />
            <b className="tree-title">{title}</b>
            <span className="spacer" />
            <button type="button" className={`ghost small tree-ai-set${aiArm ? " armed" : ""}`} title={t("tree.ai_set.hint")} onClick={installAiSet}>{aiArm ? t("tree.ai_set.confirm") : `⬇ ${t("tree.ai_set")}`}</button>
            <button type="button" className="ghost small tree-changes" onClick={() => layoutApi.changes().then(setChanges).catch(() => setChanges([]))}>{t("tree.changes")}</button>
          </div>
          <div className="strat-body tree-layout">
            <aside className="tree-pane" onDragOver={(e) => e.preventDefault()} onDrop={(e) => { if (e.target === e.currentTarget && drag.current) { editLayout(moveTo(layout, drag.current, ROOT)); drag.current = null; } }}
              onContextMenu={(e) => { if (e.target === e.currentTarget) { e.preventDefault(); setSel([]); setMenu({ x: e.clientX, y: e.clientY, key: "" }); } }}>
              <div className="tree-row root muted small">📁 Root {`[${strategiesIn(layout, ROOT).filter(isRunning).length}/${Object.keys(layout.items).length}]`}</div>
              {rows.map(treeRow)}
              {Object.keys(layout.items).length === 0 && <p className="muted small">{t(library.length ? "strat.empty_with_ind" : "tree.empty")}</p>}
            </aside>
            <div className="tree-arrows">
              <button type="button" title={t("tree.move.top")} onClick={() => arrows("top")}>⇈</button>
              <button type="button" title={t("tree.move.up")} onClick={() => arrows("up")}>↑</button>
              <button type="button" title={t("tree.move.down")} onClick={() => arrows("down")}>↓</button>
              <button type="button" title={t("tree.move.bottom")} onClick={() => arrows("bottom")}>⇊</button>
            </div>
            <div className="tree-main">
              {oneCandle && candleEditor}
              {!oneCandle && sameType && <section className="strat-edit"><TickEditor docs={selTicks} saved={savedTick} others={others} filters={scanFilters} onChange={setTick} onMeta={setTickMeta} onHint={setHint} slots={slots} timeZone={timeZone} /></section>}
              {!oneCandle && !sameType && selIds.length > 1 && <section className="strat-edit"><p className="muted">{t("tree.multi_types")}</p></section>}
              {selIds.length === 0 && <section className="strat-edit"><p className="muted">{t("tree.pick")}</p></section>}
            </div>
            <aside className="tree-manage">
              <div className="row">{lockBtn("all")}<button type="button" className="tm-all" onClick={selectAll} disabled={locks.all}>{t("tree.select_all")}</button></div>
              <div className="row">{lockBtn("none")}<button type="button" className="tm-none" onClick={deselect} disabled={locks.none}>{t("tree.deselect")}</button></div>
              <button type="button" className="tm-start" onClick={startChecked} disabled={runCount === 0}>▶ {t("tree.start_checked")}</button>
              <button type="button" className="primary tm-add" onClick={(e) => { e.stopPropagation(); setAdding((x) => !x); }}>+ {t("tree.add")}</button>
              {adding && (
                <div className="tree-types" onClick={(e) => e.stopPropagation()}>
                  <button type="button" className="ghost small tt-candle" onClick={() => add("candle")} onMouseEnter={() => setHint(t("tree.type.candle.desc"))}>{t("tree.type.candle")}</button>
                  {TICK_TYPES.map((x) => <button key={x} type="button" className={`ghost small tt-${x}`} onClick={() => add(x)} onMouseEnter={() => setHint(t(`tick.type.${x}.desc`))}>{t(`tick.type.${x}`)}</button>)}
                </div>
              )}
              <button type="button" className="tm-copy" onClick={copy} disabled={sel.length === 0} title="Ctrl+C">{t("tree.copy_btn")}</button>
              <button type="button" className="tm-paste" onClick={paste} disabled={clip.length === 0} title="Ctrl+V">{t("tree.paste")}</button>
              <div className="row">{lockBtn("del")}<button type="button" className="tm-del" onClick={remove} disabled={locks.del || sel.length === 0}>{t("tree.delete")}</button></div>
              <button type="button" className="primary tm-save" onClick={() => void saveAll()}>{t("strat.save")}{unsaved ? " **" : ""}</button>
              <button type="button" className="tm-ok" onClick={() => void saveAll().then((ok) => { if (ok) onClose(); })}>OK</button>
              {msg && <p className={`small ${msg.ok ? "up" : "down"} strat-msg`} role="status">{msg.text}</p>}
            </aside>
          </div>
          <div className="tree-hint small" role="note">{hint || t("tree.hint_default")}</div>
        </>}
        {menu && (
          <div className="ctx-menu tree-menu" style={{ left: menu.x, top: menu.y }} onClick={(e) => e.stopPropagation()}>
            <button type="button" className="tmn-new" onClick={() => { const [l, id] = newFolder(layout, menu.key.startsWith("f:") ? menu.key.slice(2) : ROOT, ""); editLayout(l); setRenaming(id); setMenu(null); }}>{t("tree.menu.new_folder")}</button>
            {menu.key.startsWith("f:") && <button type="button" onClick={() => { setRenaming(menu.key.slice(2)); setMenu(null); }}>{t("tree.menu.rename")}</button>}
            {menu.key.startsWith("f:") && folderSure && <span className="small down">{t("tree.delete_folder_sure", { name: folderName(menu.key.slice(2)) })}</span>}
            {menu.key.startsWith("f:") && <button type="button" className="tmn-del" onClick={() => {
              const id = menu.key.slice(2);
              if (!folderSure) { setFolderSure(true); return; }
              setMenu(null); setFolderSure(false);
              if (strategiesIn(layout, id).some(isOn)) { setMsg({ ok: false, text: t("tree.delete_on", { names: folderName(id) }) }); return; }
              editLayout(deleteFolder(layout, id));
            }}>{t("tree.menu.delete_folder")}</button>}
            <button type="button" className="tmn-num" onClick={() => { editLayout(renumber(layout)); setMenu(null); }}>{t("tree.menu.numbering")}</button>
            {sel.length > 0 && <>
              <span className="muted small">{t("tree.menu.move_to")}</span>
              <button type="button" onClick={() => { editLayout(moveTo(layout, sel.slice(0, 1), ROOT)); setMenu(null); }}>📁 Root</button>
              {layout.folders.map((f) => <button key={f.id} type="button" className="tmn-to" onClick={() => { editLayout(moveTo(layout, sel.slice(0, 1), f.id)); setMenu(null); }}>📁 {f.name}</button>)}
            </>}
          </div>
        )}
        {changes && (
          <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) setChanges(null); }}>
            <div className="modal changes-log" role="dialog" aria-label={t("tree.changes")}>
              <div className="modal-head"><h2>{t("tree.changes")}</h2><button type="button" className="ghost" onClick={() => setChanges(null)}>×</button></div>
              <pre className="small mono">{changes.length ? changes.slice().reverse().join("\n") : t("tree.changes_none")}</pre>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
