// Strategy on the chart: pick one of the active strategies (trading or signal); the chart draws its indicator lines
// (those on the price scale) and a panel lists its conditions — met ✓ or still missing ✗ — with the values now.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useI18n } from "./i18n.tsx";
import { condText, entryState, registerDefs, runtimeApi, strategyApi, type Inspect, type RuntimeStatus, type StrategyDoc, type TickSlot } from "./strategies.ts";
import { reasonText } from "./report-logic.ts";
import type { Study } from "./Chart.tsx";

const COLORS = ["#f0b90b", "#4aa3ff", "#c77dff", "#ff8a65", "#4dd0e1", "#aed581"];

export function useStrategyView(rt: RuntimeStatus | null, product: string, onProduct: (p: string) => void, ticks: TickSlot[] = []) {
  const { t, locale } = useI18n();
  const [sel, setSel] = useState("");
  const [ins, setIns] = useState<Inspect | null>(null);
  const [why, setWhy] = useState<string | null>(null);
  const [docs, setDocs] = useState<StrategyDoc[]>([]);
  const items = rt?.on ? rt.items : [];
  const tickSel = sel.startsWith("t:") ? sel.slice(2) : "";
  const [selId, selPair] = sel && !tickSel ? sel.split("|") : ["", ""];
  // tick strategies (one entry each, they run on many pairs)
  const tickIds = rt?.on ? [...new Set(ticks.map((x) => x.id))] : [];
  const tickOf = (id: string) => ticks.filter((x) => x.id === id);
  const item = items.find((x) => x.id === selId && x.product === selPair);
  useEffect(() => { if (sel) strategyApi.list().then((xs) => { for (const x of xs) registerDefs(x.indicators, false); setDocs(xs); }).catch(() => setDocs([])); }, [sel]);
  // the strategy left the runtime (stopped, switched off): nothing to show
  useEffect(() => { if (sel && !tickSel && rt && !item) { setSel(""); setIns(null); } if (tickSel && rt && (!rt.on || !ticks.some((x) => x.id === tickSel))) setSel(""); }, [sel, rt, item, tickSel, ticks]);
  useEffect(() => {
    setIns(null); setWhy(null);
    if (!selId || selPair !== product) return;
    let alive = true;
    const pull = () => runtimeApi.inspect(selId, selPair).then((x) => { if (alive) { setIns(x); setWhy(null); } }).catch((e) => { if (alive) { setIns(null); setWhy(typeof e === "string" ? e : "unknown"); } });
    pull();
    const id = setInterval(pull, 2000);
    return () => { alive = false; clearInterval(id); };
  }, [selId, selPair, product]);
  const doc = docs.find((d) => d.id === selId) ?? null;
  const quote = selPair.split("-")[1] ?? "USD";
  const studies: Study[] = useMemo(() => {
    if (!ins || !doc) return [];
    const { operand } = condText(t, locale, quote);
    return ins.lines.map((l, i) => {
      const op = { f: l.f, tf: l.tf, out: l.out } as Parameters<typeof operand>[0];
      for (const kv of l.params.split(" ").filter(Boolean)) { const [k, v] = kv.split("="); op[k] = +v; }
      return { key: `${l.f}|${l.out}|${l.tf}|${l.params}`, color: COLORS[i % COLORS.length], label: operand(op), points: l.points };
    });
  }, [ins, doc, t, locale, quote]);

  const select = (
    <select className="strat-on-chart" value={sel} aria-label={t("view.label")} title={t("view.hint")}
      onChange={(e) => { const v = e.target.value; setSel(v); const p = v.split("|")[1]; if (p && p !== product) onProduct(p); }}>
      <option value="">{items.length || tickIds.length ? t("view.none") : t("view.no_active")}</option>
      {items.map((x) => <option key={`${x.id}|${x.product}`} value={`${x.id}|${x.product}`}>{x.mode === "signal" ? "🔔" : "⚙"} {x.name || x.id} · {x.product}</option>)}
      {tickIds.map((id) => { const xs = tickOf(id); const x = xs[0]; return <option key={`t:${id}`} value={`t:${id}`}>{x.role === "signal" ? "🔔" : x.role === "detect" ? "◎" : "⚡"} {x.name || id} · {xs.length === 1 ? x.product : t("view.pairs", { n: xs.length })}</option>; })}
    </select>
  );

  let panel: ReactNode = null;
  if (tickSel) {
    const xs = tickOf(tickSel);
    const now = Date.now();
    const live = xs.filter((x) => x.last_trade > 0 && now - x.last_trade < 120_000).length;
    const here = xs.find((x) => x.product === product);
    const recent = xs.filter((x) => x.note_at > 0).sort((a, b) => b.note_at - a.note_at).slice(0, 8);
    const tm = (ms: number) => new Date(ms).toLocaleTimeString(locale);
    const head = xs[0];
    panel = (
      <div className="strat-view tick-view" role="status">
        <div className="sv-head">
          <b>⚡ {head?.name || tickSel}{head ? ` (${t(`tick.type.${head.type}`)})` : ""}</b>
          <button type="button" className="ghost small" onClick={() => setSel("")} aria-label={t("settings.close")}>×</button>
        </div>
        <p className="small">{t("view.tick_pairs", { n: xs.length, live, warm: xs.filter((x) => x.warm).length })}</p>
        {here && <p className="small">{product}: {here.waiting ? t(`tick.wait.${here.waiting}`) : t("tick.wait.none")}{here.last_trade === 0 ? ` · ${t("view.no_trades")}` : ""}</p>}
        <p className="muted small">{t("view.last_detects")}</p>
        {recent.length === 0 ? <p className="muted small">{t("view.no_detects")}</p> : (
          <ul className="sv-conds">{recent.map((x) => (
            <li key={x.product}><button type="button" className="linklike" onClick={() => onProduct(x.product)}>{x.product}</button> <span className="muted">{tm(x.note_at)}</span> {reasonText(x.note, t)}</li>
          ))}</ul>
        )}
      </div>
    );
  } else if (sel && selPair === product) {
    const { cond, n } = condText(t, locale, quote);
    const val = (x: number | null) => (x === null ? "—" : n(x, Math.abs(x) >= 100 ? 2 : 4));
    const st = ins && doc ? entryState(ins, doc.entry.mode) : null;
    panel = (
      <div className="strat-view" role="status">
        <div className="sv-head">
          <b>{item?.mode === "signal" ? "🔔" : "⚙"} {item?.name || selId}</b>
          <button type="button" className="ghost small" onClick={() => setSel("")} aria-label={t("settings.close")}>×</button>
        </div>
        {!ins && <p className="muted small">{why ? t(`algo.status.${why}`) !== `algo.status.${why}` ? t(`algo.status.${why}`) : why : t("view.loading")}</p>}
        {ins && doc && st && <>
          <p className={`small ${st.ready ? "up" : "muted"}`}>{st.ready ? t("view.ready") : t("view.waiting", { met: st.met, total: st.total })}</p>
          <ul className="sv-conds">
            {doc.entry.conds.map((c, i) => {
              const s = ins.conds.find((x) => x.part === "entry" && x.i === i);
              const ok = !!s && (s.ok || s.recent);
              return (
                <li key={`e${i}`} className={ok ? "ok" : "miss"}>
                  <span className="mark">{ok ? "✓" : "✗"}</span> {cond(c)}
                  {s?.seen && <span className="muted"> — {t("view.now")} {val(s.lhs)}{c.rhs ? ` / ${val(s.rhs)}` : ""}</span>}
                </li>
              );
            })}
          </ul>
          {doc.exit.conds.length > 0 && <>
            <p className="muted small">{t("view.exit")}</p>
            <ul className="sv-conds exit">
              {doc.exit.conds.map((c, i) => {
                const s = ins.conds.find((x) => x.part === "exit" && x.i === i);
                return <li key={`x${i}`} className={s?.ok ? "ok" : ""}><span className="mark">{s?.ok ? "✓" : "·"}</span> {cond(c)}{s?.seen && <span className="muted"> — {val(s.lhs)}</span>}</li>;
              })}
            </ul>
          </>}
          {studies.length > 0 && <p className="sv-legend small">{studies.map((x) => <span key={x.key}><i style={{ background: x.color }} /> {x.label}</span>)}</p>}
          {studies.length === 0 && <p className="muted small">{t("view.no_lines")}</p>}
        </>}
      </div>
    );
  }
  return { select, panel, studies: selPair === product ? studies : [] };
}
