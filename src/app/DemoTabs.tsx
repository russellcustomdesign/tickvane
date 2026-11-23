// Bottom panel tabs: market trades, my demo orders, my fills, demo balance & positions.
import { useState, type ReactNode } from "react";
import { useI18n } from "./i18n.tsx";
import { clock, price as fmtPrice, size as fmtSize } from "./format.ts";
import { demoApi, type DemoState } from "./demo.ts";
import { fmtMoney } from "./demo-logic.ts";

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
}

type Tab = "trades" | "orders" | "fills" | "balance";

export function DemoTabs({ state, onState, product, mark, timeZone, trades }: Props) {
  const { t, locale } = useI18n();
  const [tab, setTab] = useState<Tab>("trades");
  const [confirmReset, setConfirmReset] = useState(false);
  const open = state?.open ?? [];
  const tabs: [Tab, string][] = [["trades", t("demo.tab.trades")], ["orders", t("demo.tab.orders", { count: open.length })], ["fills", t("demo.tab.fills")], ["balance", t("demo.tab.balance")]];
  const run = (p: Promise<DemoState>) => { p.then(onState).catch(() => undefined); };
  const side = (s: "buy" | "sell") => <span className={s === "buy" ? "up" : "down"}>{t(s === "buy" ? "demo.buy" : "demo.sell")}</span>;
  const pct = (x: string) => `${(+x * 100).toFixed(2).replace(/\.?0+$/, "")}%`;

  return (
    <div className="dtabs">
      <div className="tabbar" role="tablist">
        {tabs.map(([k, label]) => <button key={k} type="button" role="tab" aria-selected={tab === k} className={tab === k ? "on" : ""} onClick={() => setTab(k)}>{label}</button>)}
      </div>
      <div className="tabbody" role="tabpanel">
        {tab === "trades" && trades}

        {tab === "orders" && (open.length === 0 ? <p className="muted pad">{t("demo.empty.orders")}</p> : (
          <>
            <div className="tbl-actions"><button type="button" className="ghost small" onClick={() => run(demoApi.cancelAll(null))}>{t("demo.cancel_all")}</button></div>
            <table className="tbl">
              <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("demo.col.side")}</th><th>{t("demo.col.type")}</th><th className="r">{t("demo.col.price")}</th><th className="r">{t("demo.col.size")}</th><th className="r">{t("demo.col.filled")}</th><th /></tr></thead>
              <tbody>{open.slice().reverse().map((o) => (
                <tr key={o.id}>
                  <td className="muted">{clock(locale, o.ts, timeZone)}</td><td>{o.product}</td><td>{side(o.side)}</td><td>{t(`demo.type.${o.type}`)}</td>
                  <td className="r">{fmtPrice(locale, o.price)}</td><td className="r">{fmtSize(locale, o.size)}</td><td className="r">{fmtSize(locale, o.filled)}</td>
                  <td className="r"><button type="button" className="ghost small" onClick={() => run(demoApi.cancel(o.id))}>{t("demo.cancel")}</button></td>
                </tr>))}</tbody>
            </table>
          </>
        ))}

        {tab === "fills" && ((state?.fills.length ?? 0) === 0 ? <p className="muted pad">{t("demo.empty.fills")}</p> : (
          <table className="tbl">
            <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("demo.col.side")}</th><th className="r">{t("demo.col.price")}</th><th className="r">{t("demo.col.size")}</th><th className="r">{t("demo.col.fee")}</th><th>{t("demo.col.liquidity")}</th></tr></thead>
            <tbody>{state!.fills.map((f, i) => (
              <tr key={`${f.order_id}-${i}`}>
                <td className="muted">{clock(locale, f.ts, timeZone, true)}</td><td>{f.product}</td><td>{side(f.side)}</td>
                <td className="r">{fmtPrice(locale, f.price)}</td><td className="r">{fmtSize(locale, f.size)}</td><td className="r">{fmtSize(locale, f.fee)}</td><td className="muted">{t(`demo.liq.${f.liquidity}`)}</td>
              </tr>))}</tbody>
          </table>
        ))}

        {tab === "balance" && state && (
          <div className="bal">
            <table className="tbl">
              <thead><tr><th>{t("demo.col.asset")}</th><th className="r">{t("demo.col.total")}</th><th className="r">{t("demo.col.available")}</th></tr></thead>
              <tbody>{state.balances.filter((b) => +b.total !== 0 || b.asset === state.start.asset).map((b) => (
                <tr key={b.asset}><td>{b.asset}</td><td className="r">{FIAT.has(b.asset) ? fmtMoney(locale, b.total, "0.01") : fmtSize(locale, b.total)}</td><td className="r">{FIAT.has(b.asset) ? fmtMoney(locale, b.available, "0.01") : fmtSize(locale, b.available)}</td></tr>))}</tbody>
            </table>
            {state.positions.length > 0 && (
              <table className="tbl">
                <thead><tr><th>{t("demo.col.product")}</th><th className="r">{t("demo.col.position")}</th><th className="r">{t("demo.col.avg_cost")}</th><th className="r">{t("demo.col.unrealized")}</th><th className="r">{t("demo.col.realized")}</th></tr></thead>
                <tbody>{state.positions.map((p) => {
                  const q = +p.qty, avg = q > 0 ? +p.cost / q : 0;
                  const un = p.product === product && mark && q > 0 ? q * +mark - +p.cost : null;
                  return (
                    <tr key={p.product}>
                      <td>{p.product}</td><td className="r">{fmtSize(locale, p.qty)}</td><td className="r">{q > 0 ? fmtPrice(locale, avg.toFixed(2)) : "—"}</td>
                      <td className={`r ${un === null ? "muted" : un >= 0 ? "up" : "down"}`}>{un === null ? "—" : fmtPrice(locale, un.toFixed(2))}</td>
                      <td className={`r ${+p.realized >= 0 ? "up" : "down"}`}>{fmtPrice(locale, (+p.realized).toFixed(2))}</td>
                    </tr>);
                })}</tbody>
              </table>
            )}
            <div className="bal-foot">
              <span className="muted small">{t("demo.fees", { maker: pct(state.fees.maker), taker: pct(state.fees.taker) })}</span>
              <span className="spacer" />
              {confirmReset
                ? <><span className="small">{t("demo.reset_confirm", { amount: fmtSize(locale, state.start.amount), asset: state.start.asset })}</span>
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
