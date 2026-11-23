// Strategies window: saved strategies and templates, a no-code builder, and the history test with its results.
import { useEffect, useMemo, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { tzOffsetMs } from "./sessions.ts";
import { replayApi, type RecordedDay } from "./demo.ts";
import { runtimeApi, type RuntimeStatus } from "./strategies.ts";
import { DEFAULT_ORDER, MIN_ORDER_LIFE_MIN, orderOf, runnable, type AlgoMode, type OrderPlan } from "./strategy-logic.ts";
import { SimChart } from "./SimChart.tsx";
import { StrategySearch } from "./StrategySearch.tsx";
import { isFutures, pairLabel, type Market, type ProductRow } from "./feed.ts";
import type { TradePrefs } from "./Workspace.tsx";
import { MAX_GRIDS, gridName, gridOrders, type Grid } from "./trading.ts";
import { bindingLabel } from "./hotkeys.ts";
import { BUILDER_GROUPS, CANDLE_PERIODS, FEATURES, OPS, TICK_TEMPLATES, TIMEFRAMES, describe, keyOf, makeId, metaOf, newCond, newOperand, strategyApi, templates, unitOf, type BacktestResult, type Cond, type Operand, type Rule, type StrategyDoc } from "./strategies.ts";

interface Props {
  onClose: () => void; product: string; incs: (pair: string) => { base: string; quote: string; contract?: string } | null; timeZone: string;
  prefs: TradePrefs; runtime: RuntimeStatus | null; onAlgoStart: () => void; onAlgoStop: () => void;
  /** the market of the window (search pairs come from it) and its product list */
  market: Market; products: ProductRow[] | null;
}

const clone = (d: StrategyDoc): StrategyDoc => JSON.parse(JSON.stringify(d)) as StrategyDoc;

/** Picks a measure or indicator and edits its timeframe, settings and output line. */
function OperandEditor({ o, onChange }: { o: Operand; onChange: (o: Operand) => void }) {
  const { t } = useI18n();
  const fm = metaOf(o);
  const key = keyOf(o);
  return (
    <>
      <select className="cond-f" value={key} onChange={(e) => onChange(newOperand(e.target.value, o.tf ?? 900))} aria-label={t("strat.feature")}>
        {BUILDER_GROUPS.map((g) => (
          <optgroup key={g} label={t(`strat.group.${g}`)}>
            {FEATURES.filter((f) => f.group === g && (!f.hidden || f.key === key)).map((f) => <option key={f.key} value={f.key}>{f.ind ? t(`strat.i.${f.id}`) : t(`strat.f.${f.id}`)}</option>)}
          </optgroup>
        ))}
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
        <label key={p.key} className="param">{t(`strat.p.${p.key}`)}
          <input inputMode="decimal" value={String(o[p.key] ?? p.def)} onChange={(e) => onChange({ ...o, [p.key]: +e.target.value.replace(",", ".") || 0 })} />
        </label>
      ))}
      {fm.ind && fm.outs.length > 1 && (
        <select className="cond-out" value={String(o.out ?? fm.outs[0])} onChange={(e) => onChange({ ...o, out: e.target.value })} aria-label={t("strat.out")}>
          {fm.outs.map((x) => <option key={x} value={x}>{t(`strat.o.${x}`)}</option>)}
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
    if (op === "within_pct" && !n.rhs) { n.rhs = newOperand("i:prev_day", 3600); n.value = 0.5; }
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
          onChange={(e) => { const n = { ...c }; if (e.target.value === "ind") n.rhs = fm.ind ? { ...newOperand(fm.key, c.tf ?? 900) } : newOperand("i:ema", 900); else delete n.rhs; onChange(n); }}>
          <option value="num">{t("strat.rhs.num")}</option><option value="ind">{t("strat.rhs.ind")}</option>
        </select>
      )}
      {!series && !within && !c.rhs && <><input className="cond-v" inputMode="decimal" value={String(c.value)} onChange={(e) => onChange({ ...c, value: +e.target.value.replace(",", ".") || 0 })} aria-label={t("strat.value")} /><span className="muted small">{t(`strat.u.${unit}`)}</span></>}
      {!series && c.rhs && <span className="rhs-box">{within && <span className="muted small">{t("strat.sum.of")}</span>}<OperandEditor o={c.rhs} onChange={(o) => onChange({ ...c, rhs: o })} /></span>}
      <label className="param recent">{t("strat.recent")}
        <input inputMode="numeric" value={c.recent ?? 0} onChange={(e) => { const r = Math.min(100, +e.target.value.replace(/\D/g, "") || 0); const n = { ...c }; if (r > 0) n.recent = r; else delete n.recent; onChange(n); }} />
      </label>
      <button type="button" className="ghost small" onClick={onRemove} aria-label={t("strat.remove_cond")}>×</button>
      <p className="cond-help muted small">{fm.ind ? t(`strat.ih.${c.f}`) : t(`strat.fh.${c.f}`)}{fm.group === "futures" ? ` ${t("strat.futures_soon")}` : ""}</p>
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
      <button type="button" className="ghost small add-cond" onClick={() => onChange({ ...rule, conds: [...rule.conds, newCond("i:ema", 900)] })}>+ {t("strat.add_cond")}</button>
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
  const { t, locale } = useI18n();
  const [saved, setSaved] = useState<StrategyDoc[]>([]);
  const [doc, setDoc] = useState<StrategyDoc>(() => { const d = clone(templates()[0]); d.name = t("strat.tpl.imbalance"); d.id = "imbalance"; d.description = t("strat.tpl.imbalance.desc"); return d; });
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [pair, setPair] = useState(product);
  const [source, setSource] = useState<"candles" | "recording">("candles");
  const [period, setPeriod] = useState(1);
  const [days, setDays] = useState<RecordedDay[]>([]);
  const [day, setDay] = useState("");
  const [running, setRunning] = useState(false);
  const [tab, setTab] = useState<"manual" | "algo" | "ai">("algo");
  const itemOf = (id: string) => prefs.algoItems.find((x) => x[0] === id);
  const enabledPair = (id: string) => itemOf(id)?.[1];
  const setRole = (id: string, role: "off" | AlgoMode, pair: string) => prefs.onAlgoItems(role === "off" ? prefs.algoItems.filter((x) => x[0] !== id) : [...prefs.algoItems.filter((x) => x[0] !== id), [id, pair, role]]);
  const rtItem = (id: string) => runtime?.items.find((x) => x.id === id);
  const runCount = runnable(prefs.algoItems, prefs.algoOn, prefs.manualOn).length;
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
    strategyApi.backtest({ doc, product: simItem[1], source: "candles", days: 7, intervalS: 300, baseInc: inc.base, quoteInc: inc.quote, contract: "contract" in inc ? inc.contract : undefined, offsetMin: Math.round(tzOffsetMs(Date.now(), timeZone) / 60_000) })
      .then(setSim).catch(() => setSim(null)).finally(() => setSimBusy(false));
  }, [simKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const simLabels = useMemo(() => ({ buy: t("sim.buy"), sell: t("sim.sell"), tp: "TP", sl: "SL", exit: t("sim.exit") }), [t]);
  const [ranOn, setRanOn] = useState("");
  const reload = () => { strategyApi.list().then(setSaved).catch(() => setSaved([])); };
  useEffect(reload, []);
  useEffect(() => { replayApi.days().then((d) => setDays(d)).catch(() => setDays([])); }, []);
  const pairDays = useMemo(() => days.filter((d) => d.product === pair), [days, pair]);
  useEffect(() => { setDay(pairDays[0]?.day ?? ""); }, [pairDays]);
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);

  const [searchOpen, setSearchOpen] = useState(false);
  const pick = (d: StrategyDoc, template = false) => {
    setSearchOpen(false);
    const c = clone(d);
    if (template) { c.name = t(`strat.tpl.${d.id}`); c.id = d.id; c.description = t(`strat.tpl.${d.id}.desc`); }
    setDoc(c); setResult(null); setMsg(null);
  };
  const err = (e: unknown) => setMsg({ ok: false, text: typeof e === "string" ? (t(`strat.err.${e}`) !== `strat.err.${e}` ? t(`strat.err.${e}`) : e) : t("strat.err.unknown") });
  const save = () => {
    const d = { ...doc, id: doc.id || makeId(doc.name), name: doc.name.trim() || doc.id };
    strategyApi.save(d).then((s) => {
      setDoc(s); setMsg({ ok: true, text: t("strat.saved") }); reload();
      // a running strategy picks up the saved version: drop it from the runtime and add it back
      const items = runnable(prefs.algoItems, prefs.algoOn, prefs.manualOn);
      if (enabledPair(s.id)) void runtimeApi.configure(items.filter((x) => x[0] !== s.id), prefs.manualOn).then(() => runtimeApi.configure(items, prefs.manualOn));
    }).catch(err);
  };
  const remove = () => { strategyApi.remove(doc.id).then(() => { setMsg({ ok: true, text: t("strat.deleted") }); reload(); }).catch(err); };
  const run = () => {
    const inc = incs(pair);
    if (!inc) { setMsg({ ok: false, text: t("strat.err.bad_product") }); return; }
    const [pd, iv] = CANDLE_PERIODS[period];
    setRunning(true); setResult(null); setMsg(null);
    setRanOn(source === "candles" ? `${t("strat.source.candles")} · ${t("strat.period_opt", { days: pd, tf: t(`chart.tf.${iv}`) })}` : `${t("strat.source.recording")} · ${day}`);
    strategyApi.backtest({ doc: { ...doc, id: doc.id || makeId(doc.name) }, product: pair, source, day: source === "recording" ? day : undefined, days: pd, intervalS: iv,
      baseInc: inc.base, quoteInc: inc.quote, contract: "contract" in inc ? inc.contract : undefined, offsetMin: Math.round(tzOffsetMs(Date.now(), timeZone) / 60_000) })
      .then(setResult).catch(err).finally(() => setRunning(false));
  };
  const dt = (ms: number) => new Date(ms).toLocaleString(locale, { timeZone, day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const num = (x: number, d = 2) => x.toLocaleString(locale, { maximumFractionDigits: d, minimumFractionDigits: d });
  const quote = pair.split("-")[1] ?? "USD";
  const feeWarn = doc.tp_pct !== null && doc.tp_pct <= 1.8;

  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal strategies" role="dialog" aria-modal="true" aria-label={t("strat.title")}>
        <div className="modal-head strat-head">
          <h2>{t("strat.title")}</h2>
          <div className="strat-tabs" role="tablist">
            {(["manual", "algo", "ai"] as const).map((x) => <button key={x} type="button" role="tab" aria-selected={tab === x} className={tab === x ? "on" : ""} onClick={() => setTab(x)}>{t(`strat.tab.${x}`)}</button>)}
          </div>
          <div className="strat-switches">
            <label className="check"><input type="checkbox" name="sw-manual" checked={prefs.manualOn} onChange={(e) => prefs.onManualOn(e.target.checked)} /> {t("strat.switch.manual")}</label>
            <label className="check"><input type="checkbox" name="sw-algo" checked={prefs.algoOn} onChange={(e) => prefs.onAlgoOn(e.target.checked)} /> {t("strat.switch.algo")}</label>
            <label className="check muted" title={t("strat.ai_soon")}><input type="checkbox" disabled /> {t("strat.switch.ai")}</label>
            {runtime?.on
              ? <button type="button" className="algo-btn on" onClick={onAlgoStop}>■ {t("algo.stop")}</button>
              : <button type="button" className="algo-btn" onClick={onAlgoStart} disabled={runCount === 0} title={runCount ? t("algo.start_hint") : t("algo.enable_first")}>▶ {t("algo.start")}{runCount ? ` (${runCount})` : ""}</button>}
          </div>
          <button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button>
        </div>
        {tab === "manual" && <div className="strat-body"><ManualPane prefs={prefs} /></div>}
        {tab === "ai" && <div className="strat-body"><section className="strat-edit"><h3>{t("strat.tab.ai")}</h3><p className="muted">{t("strat.ai_soon")}</p></section></div>}
        {tab === "algo" && <div className="strat-body">
          <aside className="strat-list">
            <button type="button" className="primary small" onClick={() => pick({ ...templates()[0], id: "", name: t("strat.new_name"), description: "", entry: { mode: "all", conds: [newCond("i:ema", 900)] }, exit: { mode: "any", conds: [] } })}>+ {t("strat.new")}</button>
            <h4>{t("strat.saved_list")}</h4>
            {saved.length === 0 && <p className="muted small">{t("strat.none")}</p>}
            {saved.length > 0 && <p className="muted small">{t("strat.enable_help")}</p>}
            {(["trade", "signal", "off"] as const).map((g) => {
              const list = saved.filter((s) => (itemOf(s.id)?.[2] ?? "off") === g);
              if (list.length === 0) return null;
              return (
                <div key={g} className={`strat-group g-${g}`}>
                  <h5>{t(`strat.group_role.${g}`)}{g === "signal" && !prefs.manualOn ? ` · ${t("strat.signal_needs_manual")}` : ""}{g === "trade" && !prefs.algoOn ? ` · ${t("strat.trade_needs_algo")}` : ""}</h5>
                  {list.map((s) => {
                    const it = itemOf(s.id);
                    const r = rtItem(s.id);
                    return (
                      <div key={s.id} className={`strat-row ${s.id === doc.id ? "on" : ""}`}>
                        <select className="strat-role" value={it?.[2] ?? "off"} aria-label={t("strat.role")} title={t("strat.role_hint")} onChange={(e) => setRole(s.id, e.target.value as "off" | AlgoMode, it?.[1] ?? pairFor(s.id))}>
                          <option value="off">—</option><option value="trade">⚙ {t("strat.role.trade")}</option><option value="signal">🔔 {t("strat.role.signal")}</option>
                        </select>
                        <button type="button" className="strat-item" onClick={() => pick(s)}>{s.name || s.id}</button>
                        {it && <span className="muted small mono">{it[1]}</span>}
                        {it && r && <span className={`chip small rt-${r.status.replace(":", "-")}`} title={t("algo.signals", { count: r.signals })}>{t(`algo.status.${r.status}`)}{r.open ? ` · ${r.open}` : ""}{r.waiting ? ` · ⏳${r.waiting}` : ""}</span>}
                      </div>
                    );
                  })}
                </div>
              );
            })}
            <h4>{t("strat.templates")}</h4>
            <button type="button" className={`search-open ${searchOpen ? "on" : ""}`} onClick={() => setSearchOpen(true)} title={t("search.help")}>🔍 {t("search.button")}</button>
            {templates().map((s) => <button key={s.id} type="button" className="strat-item tpl" onClick={() => pick(s, true)} title={t(`strat.tpl.${s.id}.hint`)}>{t(`strat.tpl.${s.id}`)}</button>)}
            <h4>{t("strat.tick_soon")}</h4>
            {TICK_TEMPLATES.map((id) => <button key={id} type="button" className="strat-item tpl soon" disabled title={t("strat.tick_soon_hint")}>{t(`strat.tpl.${id}`)}</button>)}
          </aside>
          {searchOpen && <StrategySearch product={product} incs={incs} market={market} products={products} onSaved={(docs) => { reload(); if (docs[0]) { setDoc(clone(docs[0])); setMsg({ ok: true, text: t("search.saved_n", { count: docs.length }) }); setSearchOpen(false); } }} />}
          {!searchOpen && <section className="strat-edit">
            <div className="row wrap">
              <label>{t("strat.side")}
                <select name="strat-side" value={doc.side ?? "long"} onChange={(e) => setDoc({ ...doc, side: e.target.value as "long" | "short" })} title={t("strat.side_hint")}>
                  <option value="long">▲ {t("strat.side.long")}</option><option value="short">▼ {t("strat.side.short")}</option>
                </select>
              </label>
              <label>{t("strat.name")}<input name="strat-name" value={doc.name} onChange={(e) => setDoc({ ...doc, name: e.target.value, id: saved.some((s) => s.id === doc.id) ? doc.id : makeId(e.target.value) })} /></label>
              <span className="muted small mono">id: {doc.id || "—"}</span>
            </div>
            <label className="desc">{t("strat.description")}
              <textarea name="strat-desc" rows={8} value={doc.description ?? ""} placeholder={t("strat.description_ph")} onChange={(e) => setDoc({ ...doc, description: e.target.value.slice(0, 4000) })} />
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
            <div className="row">
              <button type="button" className="primary" onClick={save}>{t("strat.save")}</button>
              {saved.some((s) => s.id === doc.id) && <button type="button" className="ghost" onClick={remove}>{t("strat.delete")}</button>}
              {msg && <span className={`small ${msg.ok ? "up" : "down"} strat-msg`} role="status">{msg.text}</span>}
            </div>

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
          </section>}
        </div>}
      </div>
    </div>
  );
}
