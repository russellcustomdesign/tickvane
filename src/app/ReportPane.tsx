// «Отчёты»: results of every strategy on the demo account (closed trades from the report file): trades, share of
// winners, net, average, best / worst, profit factor, open positions; a strategy's trades with the reason it entered
// (what it saw) and why the position closed.
import { useEffect, useMemo, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { reportApi, type Report } from "./strategies.ts";
import { exitKind, reasonText, summarize, type Period } from "./report-logic.ts";

interface Props { names: Record<string, { name: string; type: string }>; timeZone: string }

export function ReportPane({ names, timeZone }: Props) {
  const { t, locale } = useI18n();
  const [rep, setRep] = useState<Report | null>(null);
  const [err, setErr] = useState(false);
  const [period, setPeriod] = useState<Period>("all");
  const [pick, setPick] = useState<string | null>(null);
  const load = () => reportApi.get().then((r) => { setRep(r); setErr(false); }).catch(() => setErr(true));
  useEffect(() => { void load(); const id = setInterval(load, 5000); return () => clearInterval(id); }, []);
  const rows = useMemo(() => (rep ? summarize(rep, period, Date.now()) : []), [rep, period]);
  const n = (x: number, d = 2) => x.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });
  const sign = (x: number) => <span className={x > 0 ? "up" : x < 0 ? "down" : "muted"}>{x > 0 ? "+" : x < 0 ? "−" : ""}{n(Math.abs(x))}</span>;
  const dt = (ms: number) => new Date(ms).toLocaleString(locale, { timeZone, day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const label = (id: string) => names[id]?.name || id;
  const type = (id: string) => { const x = names[id]?.type; return !x ? "" : x === "candle" ? t("tree.type.candle") : t(`tick.type.${x}`); };
  const exitWhy = (r: string) => t(`report.exit.${exitKind(r)}`);
  const trades = rep && pick ? rep.trades.filter((x) => x.strategy === pick && summarize.inPeriod(x.closed, period, Date.now())).slice().reverse() : [];
  const open = rep && pick ? rep.open.filter((x) => x.strategy === pick) : [];
  return (
    <section className="strat-edit report-pane">
      <div className="row wrap">
        <h3>{t("report.title")}</h3>
        <label>{t("report.period")}
          <select name="report-period" value={period} onChange={(e) => setPeriod(e.target.value as Period)}>
            {(["today", "7d", "30d", "all"] as const).map((p) => <option key={p} value={p}>{t(`report.period.${p}`)}</option>)}
          </select>
        </label>
        <span className="muted small">{t("report.demo_note")}</span>
      </div>
      {err && <p className="small down">{t("report.error")}</p>}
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
            <table className="tbl"><thead><tr><th>{t("report.col.opened")}</th><th>{t("report.col.pair")}</th><th className="r">{t("report.col.entry")}</th><th>{t("report.col.why_in")}</th></tr></thead>
              <tbody>{open.map((x) => <tr key={x.id}><td className="muted">{dt(x.opened)}</td><td className="mono">{x.product}</td><td className="r">{x.entry}</td><td className="small report-why">{x.entry_reason ? reasonText(x.entry_reason, t) : "—"}</td></tr>)}</tbody></table>
          </>}
          {trades.length === 0 ? <p className="muted small">{t("report.no_trades")}</p> : (
            <table className="tbl report-trades"><thead><tr><th>{t("report.col.closed")}</th><th>{t("report.col.pair")}</th><th className="r">{t("report.col.entry")}</th><th className="r">{t("report.col.exit")}</th><th className="r">P&amp;L</th><th>{t("report.col.why_in")}</th><th>{t("report.col.why_out")}</th></tr></thead>
              <tbody>{trades.slice(0, 500).map((x) => (
                <tr key={x.id + "-" + x.closed}><td className="muted">{dt(x.closed)}</td><td className="mono">{x.product}</td><td className="r">{x.entry}</td><td className="r">{x.exit}</td><td className="r">{sign(+x.pnl)}</td>
                  <td className="small report-why">{x.entry_reason ? reasonText(x.entry_reason, t) : "—"}</td><td className="small">{exitWhy(x.exit_reason)}</td></tr>
              ))}</tbody></table>
          )}
        </div>
      )}
    </section>
  );
}
