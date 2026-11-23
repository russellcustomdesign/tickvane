// Bottom panel tabs: Balance, Active orders, Closed orders, Alerts, Reports, Market trades.
import { useState, type ReactNode } from "react";
import { useI18n } from "./i18n.tsx";
import { clock, price as fmtPrice, size as fmtSize } from "./format.ts";
import { demoApi, type DemoOrder, type DemoState } from "./demo.ts";
import { fmtMoney } from "./demo-logic.ts";
import { tradingReport } from "./reports.ts";

/** Shown with 2 decimals. */
const FIAT = new Set(["USD", "USDC", "USDT", "EUR", "GBP"]);

interface Props {
  state: DemoState | null;
  onState: (s: DemoState) => void;
  product: string;
  /** last price of the open product, for unrealized P&L */
  mark: string | null;
  timeZone: string;
  trades: ReactNode;
  onError: (code: string) => void;
  /** close a position at market (open pair only) */
  onClosePosition: (product: string) => void;
  /** switch to a pair */
  onOpenPair: (product: string) => void;
}

type Tab = "balance" | "positions" | "orders" | "closed" | "alerts" | "reports" | "trades";

export function DemoTabs({ state, onState, product, mark, timeZone, trades, onError, onClosePosition, onOpenPair }: Props) {
  const { t, locale } = useI18n();
  const [tab, setTab] = useState<Tab>("positions");
  const positions = (state?.positions ?? []).filter((p) => +p.qty > 0);
  const [confirmReset, setConfirmReset] = useState(false);
  const open = state?.open ?? [];
  const tabs: [Tab, string][] = [
    ["balance", t("demo.tab.balance")], ["positions", t("demo.tab.positions", { count: positions.length })], ["orders", t("demo.tab.orders", { count: open.length })], ["closed", t("demo.tab.closed")],
    ["alerts", t("demo.tab.alerts")], ["reports", t("demo.tab.reports")], ["trades", t("demo.tab.trades")],
  ];
  const run = (p: Promise<DemoState>) => { p.then(onState).catch((e) => onError(typeof e === "string" ? e : "unknown")); };
  const side = (s: "buy" | "sell") => <span className={s === "buy" ? "up" : "down"}>{t(s === "buy" ? "demo.buy" : "demo.sell")}</span>;
  const money = (v: string | number, quote: string) => (FIAT.has(quote) ? fmtMoney(locale, String(v), "0.01") : fmtSize(locale, (+v).toFixed(8)));
  const signed = (v: number, quote: string) => <span className={v > 0 ? "up" : v < 0 ? "down" : "muted"}>{v < 0 ? "−" : ""}{money(Math.abs(v), quote)}</span>;

  const orderRow = (o: DemoOrder, withCancel: boolean) => (
    <tr key={o.id}>
      <td className="muted">{clock(locale, o.ts, timeZone)}</td><td>{o.product}</td><td>{side(o.side)}</td><td>{t(`demo.type.${o.type}`)}</td>
      <td className="r">{fmtPrice(locale, o.price)}</td>
      {!withCancel && <td className="r">{fmtPrice(locale, o.avg)}</td>}
      <td className="r">{fmtSize(locale, o.filled)} / {fmtSize(locale, o.size)}</td>
      {!withCancel && <td className="r">{fmtSize(locale, o.fees)}</td>}
      {!withCancel && <td className={o.status === "filled" ? "up" : "muted"}>{t(`demo.status.${o.status}`)}</td>}
      {withCancel && <td className="r"><button type="button" className="ghost small" onClick={() => run(demoApi.cancel(o.id))}>{t("demo.cancel")}</button></td>}
    </tr>
  );
  const report = tradingReport(state);

  return (
    <div className="dtabs">
      <div className="tabbar" role="tablist">
        {tabs.map(([k, label]) => <button key={k} type="button" role="tab" aria-selected={tab === k} className={tab === k ? "on" : ""} onClick={() => setTab(k)}>{label}</button>)}
      </div>
      <div className="tabbody" role="tabpanel">
        {tab === "trades" && trades}

        {tab === "positions" && (positions.length === 0 ? <p className="muted pad">{t("demo.empty.positions")}</p> : (
          <table className="tbl positions">
            <thead><tr><th>{t("demo.col.product")}</th><th className="r">{t("demo.col.position")}</th><th className="r">{t("demo.col.avg_cost")}</th><th className="r">{t("demo.col.mark")}</th><th className="r">{t("demo.col.value")}</th><th className="r">{t("demo.col.unrealized")}</th><th className="r">%</th><th /></tr></thead>
            <tbody>{positions.map((p) => {
              const q = +p.qty, avg = +p.cost / q, quote = p.product.split("-")[1] ?? "";
              const live = p.product === product && !!mark;
              const value = live ? q * +mark! : null;
              const un = value === null ? null : value - +p.cost;
              const pct = un === null || +p.cost === 0 ? null : (un / +p.cost) * 100;
              return (
                <tr key={p.product}>
                  <td><button type="button" className="linklike" onClick={() => onOpenPair(p.product)} title={t("demo.open_pair")}>{p.product}</button></td>
                  <td className="r">{fmtSize(locale, p.qty)}</td>
                  <td className="r">{fmtPrice(locale, avg.toFixed(2))}</td>
                  <td className="r">{live ? fmtPrice(locale, mark) : <span className="muted" title={t("demo.mark_open_pair")}>—</span>}</td>
                  <td className="r">{value === null ? "—" : money(value, quote)}</td>
                  <td className="r">{un === null ? <span className="muted">—</span> : signed(un, quote)}</td>
                  <td className="r">{pct === null ? "" : <span className={pct >= 0 ? "up" : "down"}>{pct >= 0 ? "+" : "−"}{Math.abs(pct).toFixed(2)}%</span>}</td>
                  <td className="r">{p.product === product
                    ? <button type="button" className="ghost small bad" onClick={() => onClosePosition(p.product)}>{t("demo.close_position")}</button>
                    : <button type="button" className="ghost small" onClick={() => onOpenPair(p.product)}>{t("demo.open_pair")}</button>}</td>
                </tr>);
            })}</tbody>
          </table>
        ))}

        {tab === "orders" && (open.length === 0 ? <p className="muted pad">{t("demo.empty.orders")}</p> : (
          <>
            <div className="tbl-actions"><button type="button" className="ghost small" onClick={() => run(demoApi.cancelAll(null))}>{t("demo.cancel_all")}</button></div>
            <table className="tbl">
              <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("demo.col.side")}</th><th>{t("demo.col.type")}</th><th className="r">{t("demo.col.price")}</th><th className="r">{t("demo.col.filled")}</th><th /></tr></thead>
              <tbody>{open.slice().reverse().map((o) => orderRow(o, true))}</tbody>
            </table>
          </>
        ))}

        {tab === "closed" && ((state?.closed.length ?? 0) === 0 ? <p className="muted pad">{t("demo.empty.closed")}</p> : (
          <table className="tbl">
            <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("demo.col.side")}</th><th>{t("demo.col.type")}</th><th className="r">{t("demo.col.price")}</th><th className="r">{t("demo.col.avg")}</th><th className="r">{t("demo.col.filled")}</th><th className="r">{t("demo.col.fee")}</th><th>{t("demo.col.status")}</th></tr></thead>
            <tbody>{state!.closed.map((o) => orderRow(o, false))}</tbody>
          </table>
        ))}

        {tab === "alerts" && <p className="muted pad">{t("demo.empty.alerts")}</p>}

        {tab === "reports" && (report.rows.length === 0 ? <p className="muted pad">{t("demo.empty.reports")}</p> : (
          <>
            <div className="report-totals">
              {Object.entries(report.totals).map(([q, v]) => (
                <span key={q}>{t("report.total", { quote: q })}: <b>{signed(v.realized, q)}</b> · {t("report.fees")}: {money(v.fees, q)} · {t("report.fills", { count: v.fills })}</span>
              ))}
            </div>
            <table className="tbl">
              <thead><tr><th>{t("demo.col.product")}</th><th className="r">{t("report.col.buys")}</th><th className="r">{t("report.col.sells")}</th><th className="r">{t("report.col.bought")}</th><th className="r">{t("report.col.sold")}</th><th className="r">{t("demo.col.fee")}</th><th className="r">{t("demo.col.realized")}</th></tr></thead>
              <tbody>{report.rows.map((r) => (
                <tr key={r.product}><td>{r.product}</td><td className="r">{r.buys}</td><td className="r">{r.sells}</td><td className="r">{money(r.bought, r.quote)}</td><td className="r">{money(r.sold, r.quote)}</td><td className="r">{money(r.fees, r.quote)}</td><td className="r">{signed(r.realized, r.quote)}</td></tr>
              ))}</tbody>
            </table>
            <p className="muted small pad">{t("report.note")}</p>
          </>
        ))}

        {tab === "balance" && state && (
          <div className="bal">
            <table className="tbl">
              <thead><tr><th>{t("demo.col.asset")}</th><th className="r">{t("demo.col.total")}</th><th className="r">{t("demo.col.available")}</th></tr></thead>
              <tbody>{state.balances.filter((b) => +b.total !== 0 || b.asset === state.start.asset).map((b) => (
                <tr key={b.asset}><td>{b.asset}</td><td className="r">{FIAT.has(b.asset) ? fmtMoney(locale, b.total, "0.01") : fmtSize(locale, b.total)}</td><td className="r">{FIAT.has(b.asset) ? fmtMoney(locale, b.available, "0.01") : fmtSize(locale, b.available)}</td></tr>))}</tbody>
            </table>
            {state.positions.some((p) => +p.qty > 0) && (
              <table className="tbl">
                <thead><tr><th>{t("demo.col.product")}</th><th className="r">{t("demo.col.position")}</th><th className="r">{t("demo.col.avg_cost")}</th><th className="r">{t("demo.col.unrealized")}</th></tr></thead>
                <tbody>{state.positions.filter((p) => +p.qty > 0).map((p) => {
                  const q = +p.qty, avg = +p.cost / q, quote = p.product.split("-")[1] ?? "";
                  const un = p.product === product && mark ? q * +mark - +p.cost : null;
                  return (
                    <tr key={p.product}>
                      <td>{p.product}</td><td className="r">{fmtSize(locale, p.qty)}</td><td className="r">{fmtPrice(locale, avg.toFixed(2))}</td>
                      <td className="r">{un === null ? <span className="muted">—</span> : signed(un, quote)}</td>
                    </tr>);
                })}</tbody>
              </table>
            )}
            <div className="bal-foot">
              <span className="spacer" />
              {confirmReset
                ? <><span className="small">{t("demo.reset_confirm", { amount: fmtMoney(locale, state.start.amount, "0.01"), asset: state.start.asset })}</span>
                    <button type="button" className="ghost small bad" onClick={() => { setConfirmReset(false); run(demoApi.reset()); }}>{t("demo.reset_yes")}</button>
                    <button type="button" className="ghost small" onClick={() => setConfirmReset(false)}>{t("demo.reset_no")}</button></>
                : <button type="button" className="ghost small" onClick={() => setConfirmReset(true)}>{t("demo.reset")}</button>}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
