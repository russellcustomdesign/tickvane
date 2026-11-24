// «Индикаторы» tab of the Strategies window (block `indicators`): the owner's own indicators written as formulas.
// The list (built-in ones are read-only — copy to change), the editor (name, parameters, lines with formulas, where
// to draw), examples to start from, and a check that computes the indicator on the open pair's candles.
import { useEffect, useRef, useState } from "react";
import { createChart, ColorType, LineSeries, type UTCTimestamp } from "lightweight-charts";
import { useI18n } from "./i18n.tsx";
import { indicatorApi, type IndicatorCheck, type IndicatorItem } from "./strategies.ts";
import { IND_ID, TIMEFRAMES, formulaError, indicatorExamples, makeIndId, type IndicatorDef } from "./strategy-logic.ts";

interface Props {
  items: IndicatorItem[];
  onChanged: () => void;
  product: string;
  incs: (pair: string) => { base: string; quote: string; contract?: string } | null;
  timeZone: string;
}

const COLORS = ["#f0b90b", "#4aa3ff", "#c77dff", "#ff8a65", "#4dd0e1", "#aed581"];
const empty = (): IndicatorDef => ({ id: "", name: "", description: "", params: [{ name: "n", default: 14 }], lines: [{ name: "value", formula: "sma(close, n)" }], price_scale: true });

/** The check result: closes and price-scale lines on top, the other lines in a pane below. */
function CheckChart({ data, def }: { data: IndicatorCheck; def: IndicatorDef }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!box.current || data.times.length === 0) return;
    const c = createChart(box.current, {
      autoSize: true,
      layout: { background: { type: ColorType.Solid, color: "transparent" }, textColor: "#9fb0c3", fontFamily: "Segoe UI, system-ui, sans-serif" },
      grid: { vertLines: { color: "rgba(127,140,160,0.12)" }, horzLines: { color: "rgba(127,140,160,0.12)" } },
      timeScale: { timeVisible: true, secondsVisible: false },
    });
    const pts = (vals: (number | null)[]) => data.times.flatMap((t, i) => (vals[i] === null || vals[i] === undefined ? [] : [{ time: t as UTCTimestamp, value: vals[i] as number }]));
    c.addSeries(LineSeries, { color: "#8a97a8", lineWidth: 1, priceLineVisible: false, title: "close" }, 0).setData(pts(data.close));
    data.lines.forEach((l, k) => {
      c.addSeries(LineSeries, { color: COLORS[k % COLORS.length], lineWidth: 2, priceLineVisible: false, title: l.name }, def.price_scale ? 0 : 1).setData(pts(l.values));
    });
    c.timeScale().fitContent();
    return () => c.remove();
  }, [data, def]);
  return <div ref={box} className="ind-chart" />;
}

export function IndicatorsPane({ items, onChanged, product, timeZone }: Props) {
  const { t, locale } = useI18n();
  void timeZone;
  const [sel, setSel] = useState<string | null>(null);
  const [draft, setDraft] = useState<IndicatorDef>(empty);
  const [isNew, setIsNew] = useState(true);
  const [err, setErr] = useState<{ line: number | null; text: string } | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [tf, setTf] = useState(900);
  const [check, setCheck] = useState<IndicatorCheck | null>(null);
  const [busy, setBusy] = useState(false);
  const [sure, setSure] = useState(false);
  const item = items.find((x) => x.def.id === sel) ?? null;
  const ro = !!item?.builtin;

  const open = (d: IndicatorDef, fresh: boolean, id: string | null) => {
    setDraft(JSON.parse(JSON.stringify(d)) as IndicatorDef); setIsNew(fresh); setSel(id); setErr(null); setMsg(null); setCheck(null); setSure(false);
  };
  const fail = (e: unknown) => { const r = formulaError(String(e), t); setErr(r); };
  const prepared = (): IndicatorDef => ({ ...draft, name: draft.name.trim() || draft.id, id: isNew ? (draft.id || makeIndId(draft.name)) : draft.id });
  const save = () => {
    const d = prepared();
    if (!IND_ID.test(d.id) || d.id === "price") { setErr({ line: null, text: t("ind.bad_id") }); return; }
    if (isNew && items.some((x) => x.def.id === d.id)) { setErr({ line: null, text: t("ind.id_taken", { id: d.id }) }); return; }
    indicatorApi.save(d).then((s) => { open(s, false, s.id); setMsg(t("ind.saved")); onChanged(); }).catch(fail);
  };
  const remove = () => {
    if (!sure) { setSure(true); return; }
    indicatorApi.remove(draft.id).then(() => { open(empty(), true, null); setMsg(t("ind.deleted")); onChanged(); }).catch(fail);
  };
  const runCheck = () => {
    setBusy(true); setErr(null); setCheck(null);
    indicatorApi.check(prepared(), product, tf).then(setCheck).catch(fail).finally(() => setBusy(false));
  };
  const setLine = (k: number, v: Partial<IndicatorDef["lines"][0]>) => setDraft({ ...draft, lines: draft.lines.map((l, i) => (i === k ? { ...l, ...v } : l)) });
  const setParam = (k: number, v: Partial<IndicatorDef["params"][0]>) => setDraft({ ...draft, params: draft.params.map((p, i) => (i === k ? { ...p, ...v } : p)) });
  const n = (x: number | null) => (x === null ? "—" : x.toLocaleString(locale, { maximumFractionDigits: Math.abs(x) >= 100 ? 2 : 4 }));
  const last = (vals: (number | null)[]) => { for (let i = vals.length - 1; i >= 0; i--) if (vals[i] !== null) return vals[i]; return null; };

  return (
    <>
      <aside className="strat-list ind-list">
        <button type="button" className="primary small" onClick={() => open(empty(), true, null)}>+ {t("ind.new")}</button>
        <h4>{t("ind.mine")}</h4>
        {items.filter((x) => !x.builtin).length === 0 && <p className="muted small">{t("ind.none_yet")}</p>}
        {items.filter((x) => !x.builtin).map((x) => (
          <button key={x.def.id} type="button" className={`strat-item ${sel === x.def.id ? "on" : ""}`} onClick={() => open(x.def, false, x.def.id)}>{x.def.name || x.def.id}<span className="muted small mono"> {x.def.id}</span></button>
        ))}
        <h4>{t("ind.builtin")}</h4>
        {items.filter((x) => x.builtin).length === 0 && <p className="muted small">{t("ind.builtin_none")}</p>}
        {items.filter((x) => x.builtin).map((x) => (
          <button key={x.def.id} type="button" className={`strat-item ${sel === x.def.id ? "on" : ""}`} onClick={() => open(x.def, false, x.def.id)}>🔒 {x.def.name || x.def.id}</button>
        ))}
        <h4>{t("ind.examples")}</h4>
        <p className="muted small">{t("ind.examples_hint")}</p>
        {indicatorExamples(t).map((x) => <button key={x.id} type="button" className="strat-item tpl" onClick={() => open(x, true, null)}>{x.name}</button>)}
      </aside>
      <section className="strat-edit ind-edit">
        <div className="row wrap">
          <label>{t("ind.name")}<input name="ind-name" value={draft.name} disabled={ro} onChange={(e) => setDraft({ ...draft, name: e.target.value.slice(0, 60), id: isNew ? makeIndId(e.target.value) : draft.id })} /></label>
          <label>{t("ind.id")}<input name="ind-id" className="mono" value={draft.id} disabled={!isNew || ro} placeholder="my_ind" onChange={(e) => setDraft({ ...draft, id: e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, "").slice(0, 24) })} title={t("ind.id_hint")} /></label>
          <label className="check"><input type="checkbox" name="ind-price-scale" checked={draft.price_scale} disabled={ro} onChange={(e) => setDraft({ ...draft, price_scale: e.target.checked })} /> {t("ind.price_scale")}</label>
        </div>
        <label className="wide">{t("ind.description")}<textarea rows={2} value={draft.description} disabled={ro} onChange={(e) => setDraft({ ...draft, description: e.target.value.slice(0, 2000) })} /></label>

        <fieldset className="rule"><legend>{t("ind.params")}</legend>
          {draft.params.map((p, k) => (
            <div key={k} className="row ind-param">
              <input className="mono" aria-label={t("ind.param_name")} value={p.name} disabled={ro} onChange={(e) => setParam(k, { name: e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, "").slice(0, 24) })} />
              <span className="muted">=</span>
              <input inputMode="decimal" aria-label={t("ind.param_default")} value={String(p.default)} disabled={ro} onChange={(e) => setParam(k, { default: +e.target.value.replace(",", ".") || 0 })} />
              {!ro && <button type="button" className="ghost small" onClick={() => setDraft({ ...draft, params: draft.params.filter((_, i) => i !== k) })} aria-label={t("ind.remove")}>×</button>}
            </div>
          ))}
          {!ro && draft.params.length < 8 && <button type="button" className="ghost small add-param" onClick={() => setDraft({ ...draft, params: [...draft.params, { name: `p${draft.params.length + 1}`, default: 1 }] })}>+ {t("ind.add_param")}</button>}
        </fieldset>

        <fieldset className="rule"><legend>{t("ind.lines")}</legend>
          {draft.lines.map((l, k) => (
            <div key={k} className={`row ind-line ${err?.line === k ? "bad" : ""}`}>
              <input className="mono ind-line-name" aria-label={t("ind.line_name")} value={l.name} disabled={ro} onChange={(e) => setLine(k, { name: e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, "").slice(0, 24) })} />
              <span className="muted">=</span>
              <input className="mono ind-formula" name={`formula-${k}`} aria-label={t("ind.formula")} value={l.formula} disabled={ro} spellCheck={false} onChange={(e) => setLine(k, { formula: e.target.value.slice(0, 600) })} />
              {!ro && draft.lines.length > 1 && <button type="button" className="ghost small" onClick={() => setDraft({ ...draft, lines: draft.lines.filter((_, i) => i !== k) })} aria-label={t("ind.remove")}>×</button>}
            </div>
          ))}
          {!ro && draft.lines.length < 6 && <button type="button" className="ghost small add-line" onClick={() => setDraft({ ...draft, lines: [...draft.lines, { name: `line${draft.lines.length + 1}`, formula: "close" }] })}>+ {t("ind.add_line")}</button>}
          <details className="small ind-help"><summary>{t("ind.help_title")}</summary><p className="muted">{t("ind.help")}</p></details>
        </fieldset>

        {err && <p className="small down ind-error" role="alert">⛔ {err.text}</p>}
        {msg && <p className="small up">{msg}</p>}
        <div className="row wrap ind-actions">
          {!ro && <button type="button" className="primary ind-save" onClick={save}>{t("strat.save")}</button>}
          {ro && <button type="button" className="ind-copy" onClick={() => open({ ...draft, id: `${draft.id}_copy`.slice(0, 24), name: `${draft.name} (${t("ind.copy")})` }, true, null)}>{t("ind.make_copy")}</button>}
          {!ro && !isNew && <button type="button" className={`ghost ${sure ? "danger" : ""}`} onClick={remove}>{sure ? t("ind.delete_sure") : t("ind.delete")}</button>}
          <span className="spacer" />
          <label>{t("strat.tf")}<select value={tf} onChange={(e) => setTf(+e.target.value)}>{TIMEFRAMES.map((x) => <option key={x} value={x}>{t(`strat.tf.${x}`)}</option>)}</select></label>
          <button type="button" className="ind-check" disabled={busy} onClick={runCheck}>{busy ? t("strat.running") : `▶ ${t("ind.check", { pair: product })}`}</button>
        </div>
        {!isNew && <p className="muted small">{t("ind.strategies_copy")}</p>}
        {check && <>
          <CheckChart data={check} def={prepared()} />
          <p className="small ind-last">{t("ind.last_values")}: {check.lines.map((l) => <span key={l.name} className="mono"><b>{l.name}</b> = {n(last(l.values))} </span>)} · <span className="muted">{t("ind.warmup", { n: check.warmup })}</span></p>
        </>}
      </section>
    </>
  );
}
