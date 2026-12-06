// The bottom panel on the real account (owner 2026-11-26: «панель трейдинга как в демо»): the same tabs as the demo —
// balance, positions (coins held and futures positions), active orders (all pairs, cancel), closed orders (filled /
// cancelled, last 100), the real-account journal and the trade tape — with real Coinbase data.
import { useEffect, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";
import { RealAccount, type CbAccount, type RealOpenOrder } from "./ExchangePane.tsx";

type Tab = "balance" | "positions" | "orders" | "closed" | "log" | "trades";
interface AuditLine { at?: number; action?: string; product?: string; side?: string; kind?: string; size?: string; price?: string; value_usd?: number; ok?: boolean; result?: string; ids?: string; usd?: string }
const STABLE = new Set(["USD", "USDC", "USDT", "EUR", "GBP"]);

interface Props {
  acc: CbAccount | null; onReload: () => void; busy: boolean; banner: ReactNode; venue?: string;
  orders: RealOpenOrder[]; product: string; mark: number | null; onCancel: (ids: string[]) => void; onOpenPair: (p: string) => void;
  /** sell a held coin of the open pair by market (goes through the limits like any real order) */
  onSell?: (qty: string) => void;
  trades: ReactNode; timeZone: string;
}

export function RealTabs({ acc, onReload, busy, banner, orders, product, mark, onCancel, onOpenPair, onSell, trades, timeZone, venue }: Props) {
  const { t, locale } = useI18n();
  const [tab, setTab] = useState<Tab>("orders");
  const [closed, setClosed] = useState<RealOpenOrder[] | null>(null);
  const [log, setLog] = useState<AuditLine[] | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    if (tab === "closed") invoke<string>("cb_orders", { product: null, status: "closed" }).then((r) => { setClosed(JSON.parse(r) as RealOpenOrder[]); setErr(""); }).catch((e) => setErr(String(e)));
    if (tab === "log") invoke<string>("cb_audit", { limit: 300 }).then((r) => setLog((JSON.parse(r) as AuditLine[]).reverse())).catch((e) => setErr(String(e)));
  }, [tab]);
  const base = product.split("-")[0] ?? "";
  const held = (acc?.spot ?? []).filter((a) => !STABLE.has(a.currency) && +a.available + +a.hold > 0);
  const futPos = acc?.positions ?? [];
  const when = (s: string | number | undefined) => { if (!s) return "—"; const d = new Date(typeof s === "number" ? s : s); return Number.isNaN(+d) ? String(s) : d.toLocaleString(locale, { timeZone, day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" }); };
  const n = (v: string | number, d = 8) => { const x = +v; return Number.isFinite(x) ? x.toLocaleString(locale, { maximumFractionDigits: d }) : String(v); };
  const sideCell = (s: string) => <td className={s.toUpperCase() === "BUY" ? "up" : "down"}>{t(s.toUpperCase() === "BUY" ? "real.buy" : "real.sell")}</td>;
  const tabs: [Tab, string][] = [
    ["balance", t("demo.tab.balance")], ["positions", t("demo.tab.positions", { count: held.length + futPos.length })], ["orders", t("demo.tab.orders", { count: orders.length })],
    ["closed", t("demo.tab.closed")], ["log", t("demo.tab.log")], ["trades", t("demo.tab.trades")],
  ];
  const pairIds = orders.filter((o) => o.product === product).map((o) => o.id);
  return (
    <div className="dtabs real-tabs">
      <div className="real-banner-wrap">{banner}</div>
      <div className="tabbar real" role="tablist">
        {tabs.map(([k, label]) => <button key={k} type="button" role="tab" aria-selected={tab === k} className={tab === k ? "on" : ""} onClick={() => setTab(k)}>{label}</button>)}
      </div>
      <div className="tabbody">
        {err && <p className="small down">{err}</p>}
        {tab === "balance" && <RealAccount acc={acc} onReload={onReload} busy={busy} venue={venue} />}
        {tab === "positions" && (
          <>
            {held.length === 0 && futPos.length === 0 && <p className="muted small">{t("real.no_positions")}</p>}
            {held.length > 0 && <p className="small muted real-total">{t("real.total_value", { v: n(held.reduce((s, a) => s + (+a.available + +a.hold) * (acc?.prices?.[a.currency] ?? 0), 0), 2) })}</p>}
            {held.length > 0 && (
              <table className="tbl real-held"><thead><tr><th>{t("real.currency")}</th><th className="r">{t("real.available")}</th><th className="r">{t("real.hold")}</th><th className="r">{t("real.value")}</th><th /></tr></thead>
                <tbody>{held.map((a) => {
                  const mine = a.currency === base;
                  const total = +a.available + +a.hold;
                  const px = acc?.prices?.[a.currency] ?? (mine ? mark : null);
                  return (
                    <tr key={a.currency + a.type}>
                      <td><button type="button" className="linklike pair-link" onClick={() => onOpenPair(`${a.currency}-USD`)}>{a.currency}</button></td>
                      <td className="r">{n(a.available)}</td><td className="r">{n(a.hold)}</td>
                      <td className="r">{px ? `${n(total * px, 2)} $` : "—"}</td>
                      <td className="r">{mine && onSell && +a.available > 0 && <button type="button" className="ghost small down real-sell" onClick={() => onSell(a.available)}>{t("real.sell_all")}</button>}</td>
                    </tr>
                  );
                })}</tbody></table>
            )}
            {futPos.length > 0 && (
              <table className="tbl real-pos"><thead><tr><th>{t("real.pair")}</th><th>{t("real.side")}</th><th className="r">{t("real.contracts")}</th><th className="r">{t("real.entry")}</th><th className="r">{t("real.price")}</th><th className="r">{t("real.upnl")}</th></tr></thead>
                <tbody>{futPos.map((p) => <tr key={p.product + p.side}><td><button type="button" className="linklike pair-link" onClick={() => onOpenPair(p.product)}>{p.product}</button></td><td className={p.side.toUpperCase().includes("LONG") ? "up" : "down"}>{p.side}</td><td className="r">{p.contracts}</td><td className="r">{n(p.entry, 6)}</td><td className="r">{n(p.price, 6)}</td><td className={`r ${+p.upnl >= 0 ? "up" : "down"}`}>{n(p.upnl, 2)}</td></tr>)}</tbody></table>
            )}
          </>
        )}
        {tab === "orders" && (
          <>
            <div className="row">{pairIds.length > 0 && <button type="button" className="ghost small real-cancel-all" onClick={() => onCancel(pairIds)}>{t("real.cancel_all")}</button>}</div>
            {orders.length === 0 ? <p className="muted small">{t("real.no_open_orders")}</p> : (
              <table className="tbl real-orders"><thead><tr><th>{t("real.created")}</th><th>{t("real.pair")}</th><th>{t("real.side")}</th><th>{t("real.kind")}</th><th className="r">{t("real.price")}</th><th className="r">{t("real.filled")}</th><th /></tr></thead>
                <tbody>{orders.map((o) => (
                  <tr key={o.id} className={o.product === product ? "" : "muted"}>
                    <td className="muted">{when(o.created)}</td><td><button type="button" className="linklike pair-link" onClick={() => onOpenPair(o.product)}>{o.product}</button></td>
                    {sideCell(o.side)}<td>{o.kind.replace(/_/g, " ")}</td><td className="r">{o.price || "—"}</td><td className="r">{n(o.filled)} / {n(o.size)}</td>
                    <td className="r"><button type="button" className="ghost small real-cancel" onClick={() => onCancel([o.id])}>{t("demo.cancel")}</button></td>
                  </tr>
                ))}</tbody></table>
            )}
          </>
        )}
        {tab === "closed" && (closed === null ? <p className="muted small">{t("real.loading")}</p> : closed.length === 0 ? <p className="muted small">{t("real.no_closed")}</p> : (
          <table className="tbl real-closed"><thead><tr><th>{t("real.done")}</th><th>{t("real.pair")}</th><th>{t("real.side")}</th><th>{t("real.kind")}</th><th className="r">{t("real.price")}</th><th className="r">{t("real.avg")}</th><th className="r">{t("real.filled")}</th><th className="r">{t("real.fees")}</th><th>{t("real.status")}</th></tr></thead>
            <tbody>{closed.map((o) => (
              <tr key={o.id}><td className="muted">{when(o.done || o.created)}</td><td><button type="button" className="linklike pair-link" onClick={() => onOpenPair(o.product)}>{o.product}</button></td>
                {sideCell(o.side)}<td>{o.kind.replace(/_/g, " ")}{o.tag ? <span className="src-algo small"> · Tickvane</span> : null}</td><td className="r">{o.price || "—"}</td><td className="r">{o.avg ? n(o.avg, 8) : "—"}</td>
                <td className="r">{n(o.filled)} / {n(o.size)}</td><td className="r">{o.fees ? n(o.fees, 4) : "—"}</td><td className={o.status === "FILLED" ? "up" : "muted"}>{o.status}</td></tr>
            ))}</tbody></table>
        ))}
        {tab === "log" && (log === null ? <p className="muted small">{t("real.loading")}</p> : log.length === 0 ? <p className="muted small">{t("real.no_log")}</p> : (
          <table className="tbl real-log small"><tbody>{log.map((l, i) => (
            <tr key={i}><td className="muted">{when(l.at)}</td><td>{l.action}</td><td className="mono">{[l.product, l.side, l.kind, l.size, l.price, l.value_usd !== undefined ? `≈${l.value_usd} $` : "", l.usd ? `${l.usd} $` : "", l.ids ?? ""].filter(Boolean).join(" ")}</td>
              <td className={l.ok ? "up" : "down"}>{l.ok ? "ok" : t("real.failed")}</td><td className="muted small">{l.result ?? ""}</td></tr>
          ))}</tbody></table>
        ))}
        {tab === "trades" && trades}
      </div>
    </div>
  );
}
