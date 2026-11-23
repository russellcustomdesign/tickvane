// Trading toolbar: order size in quote currency (4 presets + custom), order type for chart clicks,
// cancel all, panic, hotkey hints. Orders themselves are placed on the chart with hotkeys.
import { useI18n } from "./i18n.tsx";
import type { TpSl } from "./trading.ts";

interface Props {
  quote: string;
  presets: number[];
  size: number;
  onSize: (n: number) => void;
  orderType: "limit" | "market";
  onOrderType: (t: "limit" | "market") => void;
  onCancelAll: () => void;
  onPanic: () => void;
  onHints: () => void;
  openOrders: number;
  message: { ok: boolean; text: string; sticky?: boolean } | null;
  onDismiss?: () => void; onOpenRisk?: () => void;
  tpsl: TpSl;
  onTpsl: (v: TpSl) => void;
  lossBlocked?: boolean;
  realizedToday?: string | null;
  startAsset?: string;
}

export function TradeBar({ quote, presets, size, onSize, orderType, onOrderType, onCancelAll, onPanic, onHints, openOrders, message, tpsl, onTpsl, lossBlocked = false, realizedToday = null, startAsset = "USD", onDismiss, onOpenRisk }: Props) {
  const { t, locale } = useI18n();
  const nf = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  return (
    <div className="tradebar" role="toolbar" aria-label={t("trade.toolbar")}>
      <span className="muted small">{t("trade.size", { quote })}</span>
      <div className="presets" role="group" aria-label={t("trade.size", { quote })}>
        {presets.map((p) => <button key={p} type="button" className={p === size ? "on" : ""} aria-pressed={p === size} onClick={() => onSize(p)}>{nf.format(p)}</button>)}
      </div>
      <input className="size-input" inputMode="decimal" aria-label={t("trade.custom_size", { quote })} value={presets.includes(size) ? "" : String(size)} placeholder={t("trade.custom")}
        onChange={(e) => { const v = +e.target.value.replace(",", "."); if (v > 0) onSize(v); }} />
      <select value={orderType} onChange={(e) => onOrderType(e.target.value as "limit" | "market")} aria-label={t("trade.order_type")}>
        <option value="limit">{t("demo.type.limit")}</option>
        <option value="market">{t("demo.type.market")}</option>
      </select>
      <label className="tpsl tp" title={t("trade.tp_hint")}>
        <input type="checkbox" checked={tpsl.tpOn} onChange={(e) => onTpsl({ ...tpsl, tpOn: e.target.checked })} /> TP %
        <input className="pct" inputMode="decimal" aria-label={t("trade.tp_pct")} defaultValue={String(tpsl.tp)} key={`tp${tpsl.tp}`}
          onBlur={(e) => { const v = +e.target.value.replace(",", "."); if (v > 0 && v <= 1000) onTpsl({ ...tpsl, tp: v }); else e.target.value = String(tpsl.tp); }} />
      </label>
      <label className="tpsl sl" title={t("trade.sl_hint")}>
        <input type="checkbox" checked={tpsl.slOn} onChange={(e) => onTpsl({ ...tpsl, slOn: e.target.checked })} /> SL %
        <input className="pct" inputMode="decimal" aria-label={t("trade.sl_pct")} defaultValue={String(tpsl.sl)} key={`sl${tpsl.sl}`}
          onBlur={(e) => { const v = +e.target.value.replace(",", "."); if (v > 0 && v < 100) onTpsl({ ...tpsl, sl: v }); else e.target.value = String(tpsl.sl); }} />
      </label>
      <button type="button" className="ghost small" onClick={onHints} title={t("hotkeys.title")}>⌨ {t("trade.hints")}</button>
      {message && !message.sticky && <span role="status" className={`small tb-msg ${message.ok ? "ok" : "bad"}`} title={message.text}>{message.text}</span>}
      {message?.sticky && (
        <span role="alert" className="small tb-refusal">⛔ {message.text}
          {onOpenRisk && <button type="button" className="link" onClick={onOpenRisk}>{t("risk.open_settings")}</button>}
          {onDismiss && <button type="button" className="x" onClick={onDismiss} aria-label={t("settings.close")} title={t("settings.close")}>×</button>}
        </span>
      )}
      <span className="spacer" />
      {realizedToday !== null && (
        <span className="small today" title={t("risk.today_hint")}>{t("risk.today")}: <b className={+realizedToday > 0 ? "up" : +realizedToday < 0 ? "down" : ""}>{+realizedToday > 0 ? "+" : ""}{nf.format(+realizedToday)} {startAsset}</b></span>
      )}
      {lossBlocked && <span className="chip chip-blocked" role="status">⛔ {t("risk.blocked")}</span>}
      <button type="button" className="ghost small" onClick={onCancelAll} disabled={openOrders === 0}>{t("demo.cancel_all")}{openOrders > 0 ? ` (${openOrders})` : ""}</button>
      <button type="button" className="panic" onClick={onPanic} title={t("trade.panic_hint")}>⚠ {t("trade.panic")}</button>
    </div>
  );
}
