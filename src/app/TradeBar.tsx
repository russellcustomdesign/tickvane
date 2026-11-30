// Trading toolbar: order size in quote currency (4 presets + custom), order type for chart clicks,
// cancel all, panic, hotkey hints. Orders themselves are placed on the chart with hotkeys.
import { useState } from "react";
import { useI18n } from "./i18n.tsx";
import { gridName, type Grid, type TpSl } from "./trading.ts";

interface Props {
  quote: string;
  presets: number[];
  /** "contracts" on futures: the buttons are contracts, not money */
  unit?: "quote" | "contracts";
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
  /** order grids (hold the grid key + click a price) */
  grids?: Grid[]; activeGrid?: number; onActiveGrid?: (i: number) => void;
  /** grid switch: on — order clicks place the active grid; off — single orders with this bar's size, type, TP and SL */
  gridOn?: boolean; onGridOn?: (on: boolean) => void;
  /** double-click a size button to change it here (owner 2026-11-26: not through Settings) */
  onPresets?: (p: number[]) => void;
  /** the refusal link's text (default «Settings → Risk») */
  linkText?: string;
  manualOn?: boolean;
  /** turn manual trading on from the bar (the «Ручная выкл.» chip) */
  onManualOn?: () => void;
  /** strategies on the live market: Start / Stop */
  algo?: { allowed: boolean; on: boolean; running: number; enabled: number };
  onAlgoStart?: () => void; onAlgoStop?: () => void;
}

export function TradeBar({ unit = "quote", quote, presets, size, onSize, orderType, onOrderType, onCancelAll, onPanic, onHints, openOrders, message, tpsl, onTpsl, lossBlocked = false, realizedToday = null, startAsset = "USD", onDismiss, onOpenRisk, grids = [], activeGrid = 0, onActiveGrid, manualOn = true, onManualOn, algo, onAlgoStart, onAlgoStop, gridOn = false, onGridOn, onPresets, linkText }: Props) {
  const { t, locale } = useI18n();
  const [editing, setEditing] = useState<number | null>(null);
  const savePreset = (i: number, text: string) => {
    setEditing(null);
    const v = +text.replace(",", ".");
    const ok = unit === "contracts" ? Number.isInteger(v) && v >= 1 && v <= 100_000 : v > 0 && v <= 10_000_000;
    if (!ok || !onPresets) return;
    const next = presets.map((x, k) => (k === i ? v : x));
    onPresets(next);
    onSize(v);
  };
  const nf = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  return (
    <div className="tradebar" role="toolbar" aria-label={t("trade.toolbar")}>
      <span className="muted small">{unit === "contracts" ? t("trade.size_contracts") : t("trade.size", { quote })}</span>
      <div className="presets" role="group" aria-label={t("trade.size", { quote })}>
        {presets.map((p, i) => editing === i
          ? <input key={`e${i}`} className="preset-edit" autoFocus inputMode="decimal" defaultValue={String(p)} aria-label={t("trade.preset_edit")}
              onBlur={(e) => savePreset(i, e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") savePreset(i, e.currentTarget.value); if (e.key === "Escape") setEditing(null); }} />
          : <button key={`${p}-${i}`} type="button" className={p === size ? "on" : ""} aria-pressed={p === size} onClick={() => onSize(p)}
              onDoubleClick={() => onPresets && setEditing(i)} title={onPresets ? t("trade.preset_hint") : undefined}>{nf.format(p)}</button>)}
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
          {onOpenRisk && <button type="button" className="link" onClick={onOpenRisk}>{linkText ?? t("risk.open_settings")}</button>}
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
      {grids.length > 0 && (
        <select className={`grid-select ${gridOn ? "on" : ""}`} value={gridOn ? activeGrid : -1} aria-label={t("grid.active")} title={t("grid.switch_hint")}
          onChange={(e) => { const v = +e.target.value; if (v < 0) onGridOn?.(false); else { onActiveGrid?.(v); onGridOn?.(true); } }}>
          <option value={-1}>▦ {t("grid.off")}</option>
          {grids.map((g, i) => <option key={i} value={i}>▦ {gridName(g, i, t("grid.default_name"))} · {t("grid.on")}</option>)}
        </select>
      )}
      {!manualOn && <button type="button" className="chip chip-muted manual-off" title={t("trade.manual_on_hint")} onClick={() => onManualOn?.()}>{t("trade.manual_off_short")}</button>}
      {algo && (algo.on
        ? <button type="button" className="algo-btn on" onClick={onAlgoStop} title={t("algo.stop_hint")}>■ {t("algo.stop")} ({algo.running}/{algo.enabled})</button>
        : <button type="button" className="algo-btn" onClick={onAlgoStart} disabled={!algo.allowed || algo.enabled === 0} title={algo.allowed ? t("algo.start_hint") : t("algo.enable_first")}>▶ {t("algo.start")}{algo.enabled > 0 ? ` (${algo.enabled})` : ""}</button>)}
    </div>
  );
}
