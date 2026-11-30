// «Отчёты»: results of every strategy on the demo account (closed trades from the report file): trades, share of
// winners, net, average, best / worst, profit factor, open positions; a strategy's trades with the reason it entered
// (what it saw) and why the position closed. «По монетам»: the same per coin, with how far the price went for (MFE)
// and against (MAE) each trade and the coin's numbers (delta, buyers' share, VWAP, …) when it opened and closed.
// «Очистить» starts a new session; the old trades and the analysis CSV stay in the reports folder.
import { Fragment, useEffect, useMemo, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { reportApi, type Report, type ReportTrade } from "./strategies.ts";
import { byCoin, exitKind, reasonText, summarize, type Period } from "./report-logic.ts";
import { ALL_FILTER_FIELDS, compact, extText, hintKey } from "./market-logic.ts";

interface Props { names: Record<string, { name: string; type: string }>; timeZone: string; /** the reports window loads the trades */ rep: Report | null; onReload: () => void; /** shown by the reports window's tabs (no own switch) */ view?: "strategies" | "coins" }

/** A field's value in the trade details. */
export function fieldText(f: string, v: number | undefined, locale: string): string {
  if (v === undefined || !Number.isFinite(v)) return "—";
  if (/^(vol|buy|sell)/.test(f)) return compact(v, locale);
  if (/^tr\d/.test(f)) return `${v.toFixed(1)}°`;
  if (f === "chg24") return `${v > 0 ? "+" : ""}${v.toFixed(2)}%`;
  if (f === "price") return String(v);
  return extText(f, v, locale);
}

export function ReportPane({ names, timeZone, view: fixed, rep, onReload }: Props) {
  const { t, locale } = useI18n();
  const err = false;
  const [period, setPeriod] = useState<Period>("all");
  const [own, setView] = useState<"strategies" | "coins">("strategies");
  const view = fixed ?? own;
  const [pick, setPick] = useState<string | null>(null);
  const [coin, setCoin] = useState<string | null>(null);
  const [open1, setOpen1] = useState<string | null>(null);
  const [sure, setSure] = useState(false);
  const [msg, setMsg] = useState("");
  const load = onReload;
  // a trade's numbers at open / close are fetched when it is opened (the list carries none)
  const [full, setFull] = useState<Record<string, ReportTrade>>({});
  useEffect(() => {
    if (!open1 || full[open1]) return;
    void reportApi.deal(open1).then((x) => { if (x) setFull((f) => ({ ...f, [open1]: x })); }).catch(() => undefined);
  }, [open1]); // eslint-disable-line react-hooks/exhaustive-deps
  const rows = useMemo(() => (rep ? summarize(rep, period, Date.now()) : []), [rep, period]);
  const coins = useMemo(() => (rep ? byCoin(rep, period, Date.now()) : []), [rep, period]);
  const n = (x: number, d = 2) => x.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });
  const sign = (x: number) => <span className={x > 0 ? "up" : x < 0 ? "down" : "muted"}>{x > 0 ? "+" : x < 0 ? "−" : ""}{n(Math.abs(x))}</span>;
  const pct = (x: number | null | undefined) => (typeof x === "number" && Number.isFinite(x) ? <span className={x > 0 ? "up" : x < 0 ? "down" : "muted"}>{x > 0 ? "+" : ""}{n(x)} %</span> : <span className="muted">—</span>);
  const dt = (ms: number) => new Date(ms).toLocaleString(locale, { timeZone, day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const label = (id: string) => names[id]?.name || id || t("deals.type.manual");
  const type = (id: string) => { const x = names[id]?.type; return !x ? "" : x === "candle" ? t("tree.type.candle") : t(`tick.type.${x}`); };
  const exitWhy = (r: string) => t(`report.exit.${exitKind(r)}`);
  const now = Date.now();
  const inP = (x: ReportTrade) => summarize.inPeriod(x.closed, period, now);
  const trades = rep && pick ? rep.trades.filter((x) => x.strategy === pick && inP(x)).slice().reverse() : [];
  const open = rep && pick ? rep.open.filter((x) => x.strategy === pick) : [];
  const coinTrades = rep && coin ? rep.trades.filter((x) => x.product === coin && inP(x)).slice().reverse() : [];
  const clear = () => {
    if (!sure) { setSure(true); setTimeout(() => setSure(false), 4000); return; }
    setSure(false);
    reportApi.clear().then((f) => { setMsg(t("report.cleared", { file: f })); setPick(null); setCoin(null); void load(); }).catch((e) => setMsg(String(e)));
  };
  const fieldName = (f: string) => { const k = `scan.f.field.${f}`; const s = t(k); return s === k ? f : s; };

  /** The coin's numbers at open and close of one trade. */
  const details = (x0: ReportTrade) => {
    const x = full[`${x0.id}-${x0.closed}`] ?? x0;
    const fields = ALL_FILTER_FIELDS.filter((f) => x.in?.[f] !== undefined || x.out?.[f] !== undefined);
    if (fields.length === 0) return <p className="muted small">{t("report.no_snap")}</p>;
    return (
      <table className="tbl report-snap small mono"><thead><tr><th>{t("report.col.field")}</th><th className="r">{t("report.col.at_open")}</th><th className="r">{t("report.col.at_close")}</th></tr></thead>
        <tbody>{fields.map((f) => <tr key={f} title={t(hintKey(f))}><td>{fieldName(f)} <span className="muted">{f}</span></td><td className="r">{fieldText(f, x.in?.[f], locale)}</td><td className="r">{fieldText(f, x.out?.[f], locale)}</td></tr>)}</tbody></table>
    );
  };
  const tradeTable = (list: ReportTrade[], showStrategy: boolean) => (list.length === 0 ? <p className="muted small">{t("report.no_trades")}</p> : (
    <table className="tbl report-trades"><thead><tr><th>{t("report.col.closed")}</th>{showStrategy ? <th>{t("report.col.strategy")}</th> : <th>{t("report.col.pair")}</th>}<th className="r">{t("report.col.entry")}</th><th className="r">{t("report.col.exit")}</th><th className="r">P&amp;L</th>
      <th className="r" title={t("report.h.mfe")}>MFE</th><th className="r" title={t("report.h.mae")}>MAE</th><th>{t("report.col.why_in")}</th><th>{t("report.col.why_out")}</th></tr></thead>
      <tbody>{list.slice(0, 500).map((x) => {
        const k = `${x.id}-${x.closed}`;
        return (
          <Fragment key={k}>
            <tr className={`report-row ${open1 === k ? "on" : ""}`} onClick={() => setOpen1(open1 === k ? null : k)} title={t("report.click_details")}>
              <td className="muted">{dt(x.closed)}</td>{showStrategy ? <td className="small">{label(x.strategy)}</td> : <td className="mono">{x.product}</td>}<td className="r">{x.entry}</td><td className="r">{x.exit}</td><td className="r">{sign(+x.pnl)}</td>
              <td className="r">{pct(x.mfe)}</td><td className="r">{pct(x.mae)}</td>
              <td className="small report-why">{x.entry_reason ? reasonText(x.entry_reason, t) : "—"}</td><td className="small">{exitWhy(x.exit_reason)}</td>
            </tr>
            {open1 === k && <tr className="report-snap-row"><td colSpan={9}>{details(x)}</td></tr>}
          </Fragment>
        );
      })}</tbody></table>
  ));

  return (
    <section className="strat-edit report-pane">
      <div className="row wrap">
        {!fixed && <h3>{t("report.title")}</h3>}
        {!fixed && <div className="seg">
          <button type="button" className={`ghost small report-view-s ${view === "strategies" ? "on" : ""}`} onClick={() => setView("strategies")}>{t("report.view.strategies")}</button>
          <button type="button" className={`ghost small report-view-c ${view === "coins" ? "on" : ""}`} onClick={() => setView("coins")}>{t("report.view.coins")}</button>
        </div>}
        <label>{t("report.period")}
          <select name="report-period" value={period} onChange={(e) => setPeriod(e.target.value as Period)}>
            {(["today", "7d", "30d", "all"] as const).map((p) => <option key={p} value={p}>{t(`report.period.${p}`)}</option>)}
          </select>
        </label>
        <button type="button" className="ghost small report-folder" title={rep?.file ?? ""} onClick={() => void reportApi.openFolder().catch((e) => setMsg(String(e)))}>📂 {t("report.folder")}</button>
        <button type="button" className={`ghost small report-clear ${sure ? "danger" : ""}`} onClick={clear} title={t("report.clear_hint")}>{sure ? t("report.clear_sure") : t("report.clear")}</button>
      </div>
      <p className="muted small">{t("report.demo_note")} {rep?.file ? t("report.file", { file: rep.file }) : ""}</p>
      {msg && <p className="small">{msg}</p>}
      {err && <p className="small down">{t("report.error")}</p>}
      {view === "strategies" && <>
        {rows.length === 0 && !err && <p className="muted">{t("report.none")}</p>}
        {rows.length > 0 && (
          <table className="tbl report-sum">
            <thead><tr><th>{t("report.col.strategy")}</th><th>{t("report.col.type")}</th><th className="r">{t("report.col.trades")}</th><th className="r">{t("report.col.win")}</th>
              <th className="r">{t("report.col.net")}</th><th className="r">{t("report.col.avg")}</th><th className="r">{t("report.col.best")}</th><th className="r">{t("report.col.worst")}</th><th className="r">PF</th><th className="r">{t("report.col.open")}</th></tr></thead>
            <tbody>{rows.map((r) => (
              <tr key={r.strategy} className={`report-row ${pick === r.strategy ? "on" : ""}`} onClick={() => setPick(pick === r.strategy ? null : r.strategy)}>
                <td>{label(r.strategy)}</td><td className="muted small">{type(r.strategy)}</td><td className="r">{r.trades}</td><td className="r">{r.trades ? `${n(r.winRate, 0)} %` : "—"}</td>
                <td className="r">{sign(r.net)}</td><td className="r">{r.trades ? sign(r.avg) : "—"}</td><td className="r">{r.trades ? sign(r.best) : "—"}</td><td className="r">{r.trades ? sign(r.worst) : "—"}</td>
                <td className="r">{r.pf === null ? "—" : n(r.pf)}</td><td className="r">{r.open || ""}</td>
              </tr>
            ))}</tbody>
            <tfoot><tr><td colSpan={4}><b>{t("report.total")}</b></td><td className="r"><b>{sign(rows.reduce((a, r) => a + r.net, 0))}</b></td><td colSpan={5} /></tr></tfoot>
          </table>
        )}
        {pick && (
          <div className="report-detail">
            <h3>{label(pick)} — {t("report.trades_of")}</h3>
            {open.length > 0 && <>
              <h4>{t("report.open_now")}</h4>
              <table className="tbl"><thead><tr><th>{t("report.col.opened")}</th><th>{t("report.col.pair")}</th><th className="r">{t("report.col.entry")}</th><th className="r">MFE</th><th className="r">MAE</th><th>{t("report.col.why_in")}</th></tr></thead>
                <tbody>{open.map((x) => <tr key={x.id}><td className="muted">{dt(x.opened)}</td><td className="mono">{x.product}</td><td className="r">{x.entry}</td><td className="r">{pct(x.mfe)}</td><td className="r">{pct(x.mae)}</td><td className="small report-why">{x.entry_reason ? reasonText(x.entry_reason, t) : "—"}</td></tr>)}</tbody></table>
            </>}
            {tradeTable(trades, false)}
          </div>
        )}
      </>}
      {view === "coins" && <>
        {coins.length === 0 && !err && <p className="muted">{t("report.none")}</p>}
        {coins.length > 0 && (
          <table className="tbl report-coins">
            <thead><tr><th>{t("report.col.pair")}</th><th className="r">{t("report.col.trades")}</th><th className="r">{t("report.col.win")}</th><th className="r">{t("report.col.net")}</th><th className="r">{t("report.col.avg")}</th>
              <th className="r" title={t("report.h.mfe")}>{t("report.col.mfe_avg")}</th><th className="r" title={t("report.h.mae")}>{t("report.col.mae_avg")}</th><th className="r">{t("report.col.open")}</th></tr></thead>
            <tbody>{coins.map((r) => (
              <tr key={r.product} className={`report-row ${coin === r.product ? "on" : ""}`} onClick={() => setCoin(coin === r.product ? null : r.product)}>
                <td className="mono">{r.product}</td><td className="r">{r.trades}</td><td className="r">{r.trades ? `${n(r.winRate, 0)} %` : "—"}</td><td className="r">{sign(r.net)}</td><td className="r">{r.trades ? sign(r.avg) : "—"}</td>
                <td className="r">{pct(r.mfe)}</td><td className="r">{pct(r.mae)}</td><td className="r">{r.open || ""}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
        {coin && <div className="report-detail"><h3>{coin} — {t("report.trades_of")}</h3>{tradeTable(coinTrades, true)}</div>}
      </>}
    </section>
  );
}
