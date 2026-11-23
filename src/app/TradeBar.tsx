// Trading toolbar: order size in quote currency (4 presets + custom), order type for chart clicks,
// cancel all, panic, hotkey hints. Orders themselves are placed on the chart with hotkeys.
import { useI18n } from "./i18n.tsx";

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
  message: { ok: boolean; text: string } | null;
}

export function TradeBar({ quote, presets, size, onSize, orderType, onOrderType, onCancelAll, onPanic, onHints, openOrders, message }: Props) {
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
      <button type="button" className="ghost small" onClick={onHints} title={t("hotkeys.title")}>⌨ {t("trade.hints")}</button>
      {message && <span role="status" className={`small ${message.ok ? "ok" : "bad"}`}>{message.text}</span>}
      <span className="spacer" />
      <button type="button" className="ghost small" onClick={onCancelAll} disabled={openOrders === 0}>{t("demo.cancel_all")}{openOrders > 0 ? ` (${openOrders})` : ""}</button>
      <button type="button" className="panic" onClick={onPanic} title={t("trade.panic_hint")}>⚠ {t("trade.panic")}</button>
    </div>
  );
}
