// Coinbase keys and the real account (M4 step 1): two keys in the Windows Credential Manager — «trade» (view +
// trade, no transfer) and «transfer» (moving money) — and a view of the real account: spot balances, the futures
// balance summary, futures positions, pending sweeps, and moving free futures cash to spot (amount typed twice).
// M4 step 2: real orders — limits (largest order, orders per day), open orders.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";

type Perm = { view: boolean; trade: boolean; transfer: boolean; portfolio: string } | { error: string } | null;
export interface CbAccount {
  keys: Record<"trade" | "transfer", { set: boolean; hint: string }> & { futures?: { set: boolean; hint: string } };
  perms: Record<"trade" | "transfer", Perm> & { futures?: Perm };
  spot?: { currency: string; available: string; hold: string; type: string }[];
  spot_error?: string;
  futures?: Record<string, string> & { error?: string };
  /** Kraken (2026-12-06): `kind` "margin" / "perp", `size` to close, `lev` the position's leverage */
  positions?: { product: string; side: string; contracts: string; entry: string; price: string; upnl: string; daily_pnl: string; expires: string; kind?: string; size?: string; lev?: number }[];
  sweeps?: { amount: string; status: string; at: string }[];
  /** USD price (mid of best bid / ask) of each held coin */
  prices?: Record<string, number>;
}

/** Limits of the real account (Settings → «Биржи»); today = real orders sent today. */
export interface RealLimits { max_order_usd: number; orders_per_day: number; today: number; /** Kraken: the owner allowed real orders */ allowed?: boolean }
/** A real order waiting to be sent: size in coins (spot) or contracts (futures). */
export interface RealOrder { product: string; side: "buy" | "sell"; kind: "limit" | "market"; size: string; price: string; mult: number; fut: boolean; base: string; /** Kraken margin leverage */ lev?: number }
/** `avg`, `fees`, `done` (last fill time) and `tag` ("tickvane" when sent from here) come with closed orders. */
export interface RealOpenOrder { id: string; product: string; side: string; kind: string; size: string; price: string; filled: string; status: string; created: string; avg?: string; fees?: string; done?: string; tag?: string }

/** Open real orders: this pair first, cancel one or all of the pair. */
export function RealOrders({ orders, product, onCancel }: { orders: RealOpenOrder[]; product: string; onCancel: (ids: string[]) => void }) {
  const { t } = useI18n();
  const mine = orders.filter((o) => o.product === product);
  const other = orders.length - mine.length;
  return (
    <div className="real-orders">
      <div className="row"><b>{t("real.orders", { n: mine.length })}</b>{other > 0 && <span className="muted small">{t("real.orders_other", { n: other })}</span>}
        {mine.length > 0 && <button type="button" className="ghost small real-cancel-all" onClick={() => onCancel(mine.map((o) => o.id))}>{t("real.cancel_all")}</button>}</div>
      {mine.length > 0 && <table className="small mono"><thead><tr><th>{t("real.side")}</th><th>{t("real.kind")}</th><th className="r">{t("real.size")}</th><th className="r">{t("real.price")}</th><th className="r">{t("real.filled")}</th><th /></tr></thead>
        <tbody>{mine.map((o) => <tr key={o.id}><td className={o.side === "BUY" ? "up" : "down"}>{o.side}</td><td>{o.kind.replace(/_/g, " ")}</td><td className="r">{o.size}</td><td className="r">{o.price || "—"}</td><td className="r">{o.filled}</td>
          <td><button type="button" className="ghost small real-cancel" onClick={() => onCancel([o.id])}>×</button></td></tr>)}</tbody></table>}
    </div>
  );
}

/** Settings → «Биржи»: the limits of the real account. */
function LimitsForm({ venue }: { venue: string }) {
  const { t } = useI18n();
  const [l, setL] = useState<RealLimits | null>(null);
  const [max, setMax] = useState("");
  const [day, setDay] = useState("");
  const [msg, setMsg] = useState("");
  useEffect(() => { invoke<string>("cb_limits_get").then((r) => { const x = JSON.parse(r) as RealLimits; setL(x); setMax(String(x.max_order_usd)); setDay(String(x.orders_per_day)); }).catch(() => undefined); }, []);
  if (!l) return null;
  const save = (allowed?: boolean) => invoke<string>("cb_limits_set", { maxOrderUsd: +max.replace(",", "."), ordersPerDay: Math.round(+day), allowed: allowed ?? null })
    .then((r) => { setL(JSON.parse(r) as RealLimits); setMsg(t("real.limits_saved")); }).catch((e) => setMsg(String(e)));
  return (
    <div className="cb-key real-limits">
      <b>{t("real.limits")}</b>
      <p className="muted xs">{t("real.limits_help")}</p>
      <div className="row">
        <label className="small">{t("real.max_order")}<input name="real-max-order" inputMode="decimal" value={max} onChange={(e) => setMax(e.target.value)} onBlur={() => void save()} /></label>
        <label className="small">{t("real.per_day")}<input name="real-per-day" inputMode="numeric" value={day} onChange={(e) => setDay(e.target.value)} onBlur={() => void save()} /></label>
      </div>
      {/* Kraken (owner 2026-12-05): real orders only after the owner allows them here */}
      {venue === "kraken" && <label className="check small real-allowed"><input type="checkbox" name="real-allowed" checked={l.allowed === true} onChange={(e) => void save(e.target.checked)} /> {t("real.allowed")}</label>}
      <p className="muted xs">{t("real.today", { n: l.today })}{msg ? ` · ${msg}` : ""}</p>
    </div>
  );
}

/** The futures summary fields worth showing, in this order. */
const FUT_KEYS = ["portfolio_value", "total_usd_balance", "cbi_usd_balance", "cfm_usd_balance", "futures_buying_power", "available_margin", "initial_margin", "unrealized_pnl", "daily_realized_pnl", "liquidation_buffer_percentage"];

const num = (s: string | undefined, locale: string, d = 2) => (s && Number.isFinite(+s) ? (+s).toLocaleString(locale, { maximumFractionDigits: d }) : s ?? "—");

/** The real account: balances, futures, positions, sweeps and the sweep form. */
export function RealAccount({ acc, onReload, busy, venue = "coinbase" }: { acc: CbAccount | null; onReload: () => void; busy: boolean; venue?: string }) {
  const { t, locale } = useI18n();
  const [amt, setAmt] = useState("");
  const [amt2, setAmt2] = useState("");
  const [msg, setMsg] = useState("");
  if (!acc) return <p className="muted small">{busy ? t("real.loading") : t("real.empty")}</p>;
  if (!acc.keys.trade.set) return <p className="muted small">{t("real.no_key")}</p>;
  const fut = acc.futures ?? {};
  return (
    <div className="real-account">
      <div className="row"><b>{t("real.spot")}</b><button type="button" className="ghost small real-reload" disabled={busy} onClick={onReload}>↻ {t("real.reload")}</button></div>
      {acc.spot_error ? <p className="down small">{acc.spot_error}</p> : (
        <table className="real-spot small mono"><thead><tr><th>{t("real.currency")}</th><th className="r">{t("real.available")}</th><th className="r">{t("real.hold")}</th></tr></thead>
          <tbody>{(acc.spot ?? []).map((a) => <tr key={a.currency + a.type}><td>{a.currency}</td><td className="r">{num(a.available, locale, 8)}</td><td className="r">{num(a.hold, locale, 8)}</td></tr>)}
            {(acc.spot ?? []).length === 0 && <tr><td colSpan={3} className="muted">{t("real.spot_empty")}</td></tr>}</tbody></table>
      )}
      {venue === "kraken" ? <KrakenFutures acc={acc} onReload={onReload} /> : <>
      <b>{t("real.futures")}</b>
      {fut.error ? <p className="muted small">{t("real.no_futures")} <span className="xs">({fut.error})</span></p> : (
        <dl className="real-fut small">{FUT_KEYS.filter((k) => fut[k] !== undefined).map((k) => <div key={k}><dt>{t(`real.f.${k}`)}</dt><dd className="mono">{num(fut[k], locale)}</dd></div>)}</dl>
      )}
      {(acc.positions ?? []).length > 0 && (
        <table className="real-pos small mono"><thead><tr><th>{t("real.pair")}</th><th>{t("real.side")}</th><th className="r">{t("real.contracts")}</th><th className="r">{t("real.entry")}</th><th className="r">{t("real.price")}</th><th className="r">{t("real.upnl")}</th></tr></thead>
          <tbody>{(acc.positions ?? []).map((p) => <tr key={p.product + p.side}><td>{p.product}</td><td className={p.side.toUpperCase().includes("LONG") ? "up" : "down"}>{p.side}</td><td className="r">{p.contracts}</td><td className="r">{num(p.entry, locale, 6)}</td><td className="r">{num(p.price, locale, 6)}</td><td className={`r ${+p.upnl >= 0 ? "up" : "down"}`}>{num(p.upnl, locale)}</td></tr>)}</tbody></table>
      )}
      {(acc.sweeps ?? []).length > 0 && <p className="small muted">{t("real.sweeps")}: {(acc.sweeps ?? []).map((s) => `${num(s.amount, locale)} $ · ${s.status}`).join("; ")}</p>}
      <div className="real-sweep">
        <b className="small">{t("real.sweep_title")}</b>
        <p className="muted xs">{t("real.sweep_help")}</p>
        {acc.keys.transfer.set ? (
          <div className="row">
            <input name="sweep-amount" inputMode="decimal" placeholder={t("real.sweep_amount")} value={amt} onChange={(e) => setAmt(e.target.value)} />
            <input name="sweep-confirm" inputMode="decimal" placeholder={t("real.sweep_confirm")} value={amt2} onChange={(e) => setAmt2(e.target.value)} />
            <button type="button" className="primary small real-sweep-go" disabled={!amt || amt !== amt2 || busy} onClick={() => {
              setMsg("…");
              invoke<string>("cb_sweep", { usd: amt, confirm: amt2 }).then((a) => { setMsg(t("real.sweep_done", { usd: a })); setAmt(""); setAmt2(""); onReload(); }).catch((e) => setMsg(String(e)));
            }}>{t("real.sweep_go")}</button>
          </div>
        ) : <p className="muted xs">{t("real.sweep_no_key")}</p>}
        {msg && <p className="small">{msg}</p>}
      </div>
      </>}
    </div>
  );
}

/** Kraken (owner 2026-12-06): the futures account (perpetuals) and the open margin and perpetual positions, each with
 *  «Закрыть» — a market order the other way that can only reduce the position. */
function KrakenFutures({ acc, onReload }: { acc: CbAccount; onReload: () => void }) {
  const { t, locale } = useI18n();
  const [msg, setMsg] = useState("");
  const fut = acc.futures ?? {};
  const close = (p: NonNullable<CbAccount["positions"]>[number]) => {
    const long = p.side.toUpperCase().includes("LONG");
    setMsg("…");
    invoke<string>("cb_order", { product: p.product, side: long ? "sell" : "buy", kind: "market", size: p.size ?? p.contracts, price: p.price || p.entry, mult: 1, postOnly: null, leverage: p.lev ?? 1, reduceOnly: true })
      .then(() => { setMsg(t("kr.closed", { pair: p.product })); setTimeout(onReload, 1500); }).catch((e) => setMsg(String(e)));
  };
  return (
    <>
      <b>{t("kr.futures")}</b>
      {/* Kraken Derivatives US (owner 2026-12-06): US perpetuals have no API for this program and the futures collateral
          cannot be read; money moves between spot and futures only in Kraken's dashboard («Transfer Funds») */}
      {fut.error ? <p className="muted small">{fut.error === "no_futures_key" ? t("kr.us_perps") : `${t("real.no_futures")} (${fut.error})`}</p> : (
        <dl className="real-fut small">{FUT_KEYS.filter((k) => fut[k] !== undefined).map((k) => <div key={k}><dt>{t(`real.f.${k}`)}</dt><dd className="mono">{num(fut[k], locale)}</dd></div>)}</dl>
      )}
      <div className="row"><button type="button" className="ghost small kr-transfer" title={t("kr.transfer_hint")} onClick={() => void invoke("kr_open_transfer").catch((e) => setMsg(String(e)))}>⇄ {t("kr.transfer")}</button></div>
      <b>{t("kr.positions")}</b>
      {(acc.positions ?? []).length === 0 ? <p className="muted small">{t("kr.no_positions")}</p> : (
        <table className="real-pos small mono"><thead><tr><th>{t("real.pair")}</th><th>{t("real.side")}</th><th className="r">{t("real.contracts")}</th><th className="r">{t("real.entry")}</th><th className="r">{t("real.price")}</th><th className="r">{t("real.upnl")}</th><th /></tr></thead>
          <tbody>{(acc.positions ?? []).map((p) => <tr key={p.product + p.side}><td>{p.product}{p.lev && p.lev > 1 ? ` ×${p.lev}` : ""}</td><td className={p.side.toUpperCase().includes("LONG") ? "up" : "down"}>{p.side}</td><td className="r">{p.contracts}</td><td className="r">{num(p.entry, locale, 6)}</td><td className="r">{num(p.price, locale, 6)}</td><td className={`r ${+p.upnl >= 0 ? "up" : "down"}`}>{num(p.upnl, locale)}</td>
            <td className="r"><button type="button" className="ghost small down kr-close" onClick={() => close(p)}>{t("kr.close")}</button></td></tr>)}</tbody></table>
      )}
      {msg && <p className="small">{msg}</p>}
    </>
  );
}

function KeyForm({ slot, acc, onSaved, venue }: { slot: "trade" | "transfer" | "futures"; acc: CbAccount | null; onSaved: () => void; venue: string }) {
  // Kraken (owner 2026-12-05): «API Key» + «Private Key», one trade key
  const kr = venue === "kraken";
  const { t } = useI18n();
  const [name, setName] = useState("");
  const [secret, setSecret] = useState("");
  const [err, setErr] = useState("");
  const k = slot === "futures" ? acc?.keys.futures : acc?.keys[slot];
  const p = slot === "futures" ? acc?.perms.futures : acc?.perms[slot];
  const chip = (on: boolean, label: string, bad = false) => <span className={`chip small ${on ? (bad ? "down" : "up") : "muted"}`}>{on ? "✓" : "✕"} {label}</span>;
  return (
    <div className={`cb-key cb-key-${slot}`}>
      <b>{t(slot === "futures" ? "kr.slot.futures" : `cb.slot.${slot}`)}</b> {k?.set && <span className="muted small">· {t("cb.saved")} …{k.hint}</span>}
      <p className="muted xs">{t(slot === "futures" ? "kr.slot_help.futures" : kr ? "kr.slot_help" : `cb.slot_help.${slot}`)}</p>
      {p && "error" in p && <p className="down small">{p.error}</p>}
      {p && !("error" in p) && <div className="row">{chip(p.view, t("cb.perm.view"))}{chip(p.trade, t("cb.perm.trade"), slot === "transfer" && p.trade)}{chip(p.transfer, t("cb.perm.transfer"), slot === "trade" && p.transfer)}</div>}
      {p && !("error" in p) && slot === "trade" && p.transfer && <p className="down small">{t(kr ? "kr.warn_withdraw" : "cb.warn_trade_transfer")}</p>}
      <div className="row">
        <input name={`cb-${slot}-name`} placeholder={t(kr ? "kr.name" : "cb.name")} value={name} onChange={(e) => setName(e.target.value)} autoComplete="off" />
        <input name={`cb-${slot}-secret`} type="password" placeholder={t(kr ? "kr.secret" : "cb.secret")} value={secret} onChange={(e) => setSecret(e.target.value)} autoComplete="off" />
        <button type="button" className="primary small cb-save" disabled={!name.trim() || !secret.trim()} onClick={() => {
          setErr("");
          invoke("cb_key_set", { slot, name, secret }).then(() => { setName(""); setSecret(""); onSaved(); }).catch((e) => setErr(String(e).startsWith("ecdsa_key") ? t("cb.err_ecdsa") : String(e)));
        }}>{t("cb.save")}</button>
        {k?.set && <button type="button" className="ghost small cb-clear" onClick={() => void invoke("cb_key_clear", { slot }).then(onSaved)}>{t("cb.clear")}</button>}
      </div>
      {err && <p className="down small">{err}</p>}
    </div>
  );
}

/** Settings → «Биржи»: the keys and the real account. */
export function ExchangePane({ venue = "coinbase" }: { venue?: string }) {
  const { t } = useI18n();
  const [acc, setAcc] = useState<CbAccount | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const load = () => { setBusy(true); setErr(""); invoke<string>("cb_account").then((r) => setAcc(JSON.parse(r) as CbAccount)).catch((e) => setErr(String(e))).finally(() => setBusy(false)); };
  useEffect(load, []);
  return (
    <div className="form exchange-pane">
      <p className="muted small">{t(venue === "kraken" ? "kr.help" : "cb.help")}</p>
      <KeyForm slot="trade" acc={acc} onSaved={load} venue={venue} />
      {venue !== "kraken" && <KeyForm slot="transfer" acc={acc} onSaved={load} venue={venue} />}
      <LimitsForm venue={venue} />
      {err && <p className="down small">{err}</p>}
      <RealAccount acc={acc} onReload={load} busy={busy} venue={venue} />
    </div>
  );
}
