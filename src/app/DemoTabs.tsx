// Bottom panel tabs: Balance, Active orders, Closed orders, Alerts, Reports, Market trades.
import { useState, type ReactNode } from "react";
import { humanNotes } from "./report-logic.ts";
import { useI18n } from "./i18n.tsx";
import { clock, dateShort, price as fmtPrice, size as fmtSize } from "./format.ts";
import { demoApi, sourceLabel, type DemoOrder, type DemoState } from "./demo.ts";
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
  /** close one position at market (open pair only) */
  onClosePosition: (id: number) => void;
  /** tp / sl: price text, "" clears, undefined leaves as is */
  onSetTpSl: (id: number, tp?: string, sl?: string) => void;
  onMerge: (ids: number[]) => void;
  /** open the split menu at x / y */
  onSplit: (id: number, x: number, y: number) => void;
  /** switch to a pair */
  onOpenPair: (product: string) => void;
  /** alerts before this time are hidden; «Очистить» moves it to now */
  alertsSince?: number;
  onClearAlerts?: () => void;
}

type Tab = "balance" | "positions" | "orders" | "closed" | "alerts" | "reports" | "log" | "trades";

export function DemoTabs({ state, onState, product, mark, timeZone, trades, onError, onClosePosition, onOpenPair, onSetTpSl, onMerge, onSplit, alertsSince = 0, onClearAlerts }: Props) {
  const { t, locale } = useI18n();
  const [tab, setTab] = useState<Tab>("positions");
  const positions = state?.open_positions ?? [];
  const [picked, setPicked] = useState<number[]>([]);
  const live = new Set(positions.map((p) => p.id));
  if (picked.some((id) => !live.has(id))) setPicked(picked.filter((id) => live.has(id)));
  const pickedSame = picked.length >= 2 && new Set(positions.filter((p) => picked.includes(p.id)).map((p) => p.product)).size === 1;
  const [confirmReset, setConfirmReset] = useState(false);
  const open = state?.open ?? [];
  const clouds = state?.clouds ?? [];
  const signals = (state?.log ?? []).filter((l) => l.kind === "signal" && l.ts > alertsSince);
  const tabs: [Tab, string][] = [
    ["balance", t("demo.tab.balance")], ["positions", t("demo.tab.positions", { count: positions.length })], ["orders", t("demo.tab.orders", { count: open.length + clouds.length })], ["closed", t("demo.tab.closed")],
    ["alerts", signals.length ? `${t("demo.tab.alerts")} (${signals.length})` : t("demo.tab.alerts")], ["reports", t("demo.tab.reports")], ["log", t("demo.tab.log")], ["trades", t("demo.tab.trades")],
  ];
  const run = (p: Promise<DemoState>) => { p.then(onState).catch((e) => onError(typeof e === "string" ? e : "unknown")); };
  const side = (s: "buy" | "sell") => <span className={s === "buy" ? "up" : "down"}>{t(s === "buy" ? "demo.buy" : "demo.sell")}</span>;
  const money = (v: string | number, quote: string) => (FIAT.has(quote) ? fmtMoney(locale, String(v), "0.01") : fmtSize(locale, (+v).toFixed(8)));
  const signed = (v: number, quote: string) => <span className={v > 0 ? "up" : v < 0 ? "down" : "muted"}>{v < 0 ? "−" : ""}{money(Math.abs(v), quote)}</span>;

  const orderRow = (o: DemoOrder, withCancel: boolean) => (
    <tr key={o.id}>
      <td className="muted">{clock(locale, o.ts, timeZone)}</td><td><button type="button" className="linklike pair-link" onClick={() => onOpenPair(o.product)} title={t("demo.open_pair")}>{o.product}</button></td><td>{side(o.side)}</td><td>{t(`demo.type.${o.type}`)}{o.source && o.source !== "manual" && <span className="src-algo small"> · {sourceLabel(o.source, "")}</span>}</td>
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
          <>
            <div className="tbl-actions">
              <span className="muted small">{t(state?.merge_positions ? "demo.merge_on" : "demo.merge_off")}</span>
              <span className="spacer" />
              <button type="button" className="ghost small" onClick={() => setPicked(positions.filter((p) => p.product === product).map((p) => p.id))} disabled={!positions.some((p) => p.product === product)}>{t("demo.select_pair", { pair: product })}</button>
              <button type="button" className="ghost small merge-btn" disabled={!pickedSame} onClick={() => { onMerge(picked); setPicked([]); }} title={picked.length >= 2 && !pickedSame ? t("demo.merge_mixed") : t("demo.merge_hint")}>{t("demo.merge", { count: picked.length })}</button>
            </div>
            <table className="tbl positions">
              <thead><tr><th><input type="checkbox" aria-label={t("demo.select_all")} title={t("demo.select_all")}
                checked={positions.length > 0 && picked.length === positions.length} ref={(el) => { if (el) el.indeterminate = picked.length > 0 && picked.length < positions.length; }}
                onChange={(e) => setPicked(e.target.checked ? positions.map((p) => p.id) : [])} /></th><th>#</th><th>{t("demo.col.product")}</th><th>{t("demo.col.source")}</th><th className="r">{t("demo.col.position")}</th><th className="r">{t("demo.col.entry")}</th><th className="r">{t("demo.col.mark")}</th><th className="r">{t("demo.col.unrealized")}</th><th className="r">%</th><th className="r">TP</th><th className="r">SL</th><th /></tr></thead>
              <tbody>{positions.map((p) => {
                const q = +p.qty, futp = p.lev !== undefined, quote = futp ? "USD" : p.product.split("-")[1] ?? "";
                const m = p.product === product && mark ? mark : state?.marks?.[p.product] ?? null;
                const live = !!m;
                // futures: (mark − entry) × contracts × contract size, reversed for a short, minus the entry fees; % of the margin
                const un = !m ? null : futp && p.entry ? ((+m - +p.entry) * (p.short ? -1 : 1) * q * +(p.contract ?? 0)) - +p.cost : q * +m - +p.cost;
                const base = futp ? +(p.margin ?? 0) : +p.cost;
                const pct = un === null || base === 0 ? null : (un / base) * 100;
                const stop = (which: "tp" | "sl", v: string | null) => (
                  <input className={`stop ${which}`} inputMode="decimal" key={`${which}${p.id}-${v ?? ""}`} defaultValue={v === null ? "" : String(+v)} placeholder="—" aria-label={`${which.toUpperCase()} #${p.id}`}
                    onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }}
                    onBlur={(e) => { const x = e.target.value.trim().replace(",", "."); if (x !== (v === null ? "" : String(+v))) (which === "tp" ? onSetTpSl(p.id, x, undefined) : onSetTpSl(p.id, undefined, x)); }} />
                );
                return (
                  <tr key={p.id}>
                    <td><input type="checkbox" aria-label={`#${p.id}`} checked={picked.includes(p.id)} onChange={(e) => setPicked((x) => (e.target.checked ? [...x, p.id] : x.filter((i) => i !== p.id)))} /></td>
                    <td className="muted">{p.id}</td>
                    <td><button type="button" className="linklike" onClick={() => onOpenPair(p.product)} title={t("demo.open_pair")}>{p.product}</button></td>
                    <td className={`small ${p.source && p.source !== "manual" ? "src-algo" : "muted"}`} title={p.source && p.source !== "manual" ? t("demo.source.algo_hint") : ""}>{sourceLabel(p.source, t("demo.source.manual"))}</td>
                    <td className="r">{futp ? <span title={t("futures.pos_hint", { margin: fmtMoney(locale, p.margin ?? "0", "0.01"), liq: p.liq ? fmtPrice(locale, p.liq) : "—" })}><span className={p.short ? "down" : "up"}>{p.short ? "S" : "L"} {p.lev}×</span> {fmtSize(locale, p.qty)}</span> : fmtSize(locale, p.qty)}</td>
                    <td className="r">{fmtPrice(locale, p.entry)}</td>
                    <td className="r">{live ? fmtPrice(locale, m) : <span className="muted" title={t("demo.mark_open_pair")}>—</span>}</td>
                    <td className="r">{un === null ? <span className="muted">—</span> : signed(un, quote)}</td>
                    <td className="r">{pct === null ? "" : <span className={pct >= 0 ? "up" : "down"}>{pct >= 0 ? "+" : "−"}{Math.abs(pct).toFixed(2)}%</span>}</td>
                    <td className="r">{stop("tp", p.tp)}</td>
                    <td className="r">{stop("sl", p.sl)}</td>
                    <td className="r nowrap">
                      <button type="button" className="ghost small split-btn" onClick={(e) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); onSplit(p.id, r.left, r.bottom); }}>{t("split.button")}</button>{" "}
                      <button type="button" className="ghost small bad" onClick={() => onClosePosition(p.id)}>{t("demo.close_position")}</button></td>
                  </tr>);
              })}</tbody>
            </table>
          </>
        ))}

        {tab === "orders" && (open.length + clouds.length === 0 ? <p className="muted pad">{t("demo.empty.orders")}</p> : (
          <>
            <div className="tbl-actions">
              <span className="muted small">{t("cloud.venue", { open: open.length, max: state?.venue_max_open ?? 450 })}</span>
              <button type="button" className="ghost small" onClick={() => run(demoApi.cancelAll(null))}>{t("demo.cancel_all")}</button>
            </div>
            {open.length > 0 && <table className="tbl">
              <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("demo.col.side")}</th><th>{t("demo.col.type")}</th><th className="r">{t("demo.col.price")}</th><th className="r">{t("demo.col.filled")}</th><th /></tr></thead>
              <tbody>{open.slice().reverse().map((o) => orderRow(o, true))}</tbody>
            </table>}
            {clouds.length > 0 && <>
              <h4 className="cloud-title">☁ {t("cloud.title", { count: clouds.length })}</h4>
              <table className="tbl clouds">
                <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("demo.col.source")}</th><th>{t("demo.col.side")}</th><th className="r">{t("demo.col.price")}</th><th className="r">{t("cloud.trigger")}</th><th className="r">{t("cloud.back")}</th><th className="r">{t("demo.col.filled")}</th><th>{t("demo.col.status")}</th><th /></tr></thead>
                <tbody>{clouds.slice().reverse().map((c) => (
                  <tr key={c.id}>
                    <td className="muted">{clock(locale, c.created, timeZone)}</td><td><button type="button" className="linklike pair-link" onClick={() => onOpenPair(c.product)} title={t("demo.open_pair")}>{c.product}</button></td>
                    <td className={`small ${c.source !== "manual" ? "src-algo" : "muted"}`}>{sourceLabel(c.source, t("demo.source.manual"))}</td>
                    <td>{side(c.side)}</td><td className="r">{fmtPrice(locale, c.price)}</td><td className="r">{fmtPrice(locale, c.trigger)}</td><td className="r muted">{fmtPrice(locale, c.back)}</td>
                    <td className="r">{fmtSize(locale, c.size)}</td>
                    <td className="small">{c.live ? <span className="up">{t("cloud.in_book", { id: c.live })}</span> : <span className="muted">{t("cloud.waiting")}</span>}{c.expires ? <span className="muted"> · {t("cloud.until", { time: clock(locale, c.expires, timeZone) })}</span> : null}</td>
                    <td className="r"><button type="button" className="ghost small" onClick={() => run(demoApi.cloudCancel(c.id))}>{t("demo.cancel")}</button></td>
                  </tr>))}</tbody>
              </table>
            </>}
          </>
        ))}

        {tab === "closed" && ((state?.closed.length ?? 0) === 0 ? <p className="muted pad">{t("demo.empty.closed")}</p> : (
          <table className="tbl">
            <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("demo.col.side")}</th><th>{t("demo.col.type")}</th><th className="r">{t("demo.col.price")}</th><th className="r">{t("demo.col.avg")}</th><th className="r">{t("demo.col.filled")}</th><th className="r">{t("demo.col.fee")}</th><th>{t("demo.col.status")}</th></tr></thead>
            <tbody>{state!.closed.map((o) => orderRow(o, false))}</tbody>
          </table>
        ))}

        {tab === "log" && ((state?.log?.length ?? 0) === 0 ? <p className="muted pad">{t("demo.empty.log")}</p> : (
          <table className="tbl log">
            <thead><tr><th>{t("demo.col.time")}</th><th>{t("log.col.event")}</th><th>{t("demo.col.product")}</th><th>{t("log.col.detail")}</th></tr></thead>
            <tbody>{state!.log!.map((l, i) => (
              <tr key={`${l.ts}-${i}`} className={`log-${l.kind}`}>
                <td className="muted">{clock(locale, l.ts, timeZone, true)}</td><td>{t(`log.kind.${l.kind}`)}</td><td>{l.product}</td><td className="detail">{humanNotes(l.detail, t).replace(/: ([a-z_]+)$/, (_, c: string) => `: ${t(`demo.error.${c}`)}`)}</td>
              </tr>))}</tbody>
          </table>
        ))}

        {tab === "alerts" && (signals.length === 0 ? <p className="muted pad">{t("demo.empty.alerts")}</p> : (
          <>
          <div className="tbl-actions">
            <span className="muted small">{t("alerts.count", { count: signals.length })}</span>
            <span className="spacer" />
            <button type="button" className="ghost small clear-alerts" onClick={() => onClearAlerts?.()}>{t("alerts.clear")}</button>
          </div>
          <table className="tbl alerts">
            <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.product")}</th><th>{t("alerts.col.signal")}</th><th /></tr></thead>
            <tbody>{signals.map((l, i) => (
              <tr key={`${l.ts}-${i}`}><td className="muted">{clock(locale, l.ts, timeZone, true)}</td><td>{l.product}</td><td>🔔 {humanNotes(l.detail, t)}</td>
                <td className="r"><button type="button" className="ghost small" onClick={() => onOpenPair(l.product)}>{t("alerts.open")}</button></td></tr>))}</tbody>
          </table>
          </>
        ))}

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
            {(state?.closed_positions?.length ?? 0) > 0 && (
              <table className="tbl closed-positions">
                <thead><tr><th>{t("demo.col.time")}</th><th>{t("demo.col.date")}</th><th>#</th><th>{t("demo.col.product")}</th><th>{t("demo.col.source")}</th><th className="r">{t("demo.col.entry")}</th><th className="r">{t("demo.col.exit")}</th><th className="r">{t("demo.col.realized")}</th><th>{t("demo.col.reason")}</th></tr></thead>
                <tbody>{state!.closed_positions!.map((c) => (
                  <tr key={`${c.id}-${c.closed}`}><td className="muted">{clock(locale, c.closed, timeZone)}</td><td className="muted">{dateShort(locale, c.closed, timeZone)}</td><td className="muted">{c.id}</td><td><button type="button" className="linklike pair-link" onClick={() => onOpenPair(c.product)} title={t("demo.open_pair")}>{c.product}</button></td><td className="muted small">{sourceLabel(c.source, t("demo.source.manual"))}</td>
                    <td className="r">{fmtPrice(locale, c.entry)}</td><td className="r">{fmtPrice(locale, c.exit)}</td><td className="r">{signed(+c.realized, c.product.split("-")[1] ?? "")}</td>
                    <td>{c.reason.startsWith("strategy:") ? `⚙ ${t("demo.reason.strategy")}` : t(`demo.reason.${c.reason || "sell"}`)}</td></tr>))}</tbody>
              </table>
            )}
          </>
        ))}

        {tab === "balance" && state && (
          <div className="bal">
            <table className="tbl">
              <thead><tr><th>{t("demo.col.asset")}</th><th className="r">{t("demo.col.total")}</th><th className="r">{t("demo.col.available")}</th></tr></thead>
              <tbody>{state.balances.filter((b) => +b.total !== 0 || b.asset === state.start.asset).map((b) => (
                <tr key={b.asset}><td>{b.asset}</td><td className="r">{FIAT.has(b.asset) ? fmtMoney(locale, b.total, "0.01") : fmtSize(locale, b.total)}</td><td className="r">{FIAT.has(b.asset) ? fmtMoney(locale, b.available, "0.01") : fmtSize(locale, b.available)}</td></tr>))}
                {+(state.margin_used ?? 0) > 0 && <tr className="margin-row"><td>{t("futures.margin_used", { asset: state.start.asset })}</td><td className="r">{fmtMoney(locale, state.margin_used!, "0.01")}</td><td className="r muted">—</td></tr>}</tbody>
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
