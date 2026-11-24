// Settings window (☰ in the top-left corner): General, Trading, Hotkeys, Demo account.
import type { Market } from "./feed.ts";
import { useEffect, useState, type MouseEvent as RMouseEvent, useRef } from "react";
import { useI18n } from "./i18n.tsx";
import { LOCALES, LOCALE_LABELS, type Locale } from "../blocks/localization/index.ts";
import { ACTIONS, GRID_ACTIONS, MOUSE_ACTIONS, MOD_CHOICES, MOUSE_TRIGGERS, DEFAULT_BINDINGS, bindingLabel, conflicts, keyBinding, mouseAllowed, mouseBinding, splitMouse, type Bindings, type HotkeyAction } from "./hotkeys.ts";
import type { ThemeSetting } from "./theme.ts";
import type { DemoState } from "./demo.ts";
import { fmtMoney } from "./demo-logic.ts";
import { recordApi } from "./demo.ts";
import { StoragePane } from "./StoragePane.tsx";
import { tzOffsetMs } from "./sessions.ts";

type Tab = "general" | "trading" | "risk" | "hotkeys" | "data" | "storage" | "demo";

interface Props {
  onClose: () => void;
  themeSetting: ThemeSetting; onTheme: (t: ThemeSetting) => void;
  presets: number[]; onPresets: (p: number[]) => void;
  bindings: Bindings; onBindings: (b: Bindings) => void;
  demo: DemoState | null; onDemoReset: () => void;
  onMergeMode: (on: boolean) => void;
  timeZone: string;
  onRisk: (r: { maxOrder: string; maxLoss: string; maxPositions: number; dupMs: number; dayOffsetMin: number }) => void;
  recordOn: boolean; onRecord: (on: boolean) => void;
  recordFav?: boolean; onRecordFav?: (on: boolean) => void;
  tickHistory?: number; onTickHistory?: (n: number) => void;
  initialTab?: string;
  keepDays?: number; onKeepDays?: (days: number) => void;
  /** spot or futures (the same switch as in the header) */
  market?: Market; onMarket?: (m: Market) => void;
}

export function SettingsDialog({ onClose, themeSetting, onTheme, presets, onPresets, bindings, onBindings, demo, onDemoReset, onMergeMode, timeZone, onRisk, recordOn, onRecord, recordFav = true, onRecordFav, tickHistory = 50_000, onTickHistory, initialTab, keepDays = 30, onKeepDays, market, onMarket }: Props) {
  const r = demo?.risk;
  const [maxOrder, setMaxOrder] = useState(r?.max_order_quote ?? "");
  const [maxLoss, setMaxLoss] = useState(r?.max_daily_loss ?? "");
  const [maxPos, setMaxPos] = useState(r?.max_positions ? String(r.max_positions) : "");
  const [dup, setDup] = useState(String(r?.dup_ms ?? 700));
  const [rec, setRec] = useState<{ bytes: number; dir: string; journal_bytes?: number; journal_dir?: string } | null>(null);
  useEffect(() => { recordApi.info().then(setRec).catch(() => setRec(null)); }, [recordOn]);
  const saveRisk = () => onRisk({
    maxOrder: maxOrder.trim().replace(",", "."), maxLoss: maxLoss.trim().replace(",", "."), maxPositions: Math.max(0, Math.floor(+maxPos || 0)),
    dupMs: Math.max(0, Math.floor(+dup || 0)), dayOffsetMin: Math.round(tzOffsetMs(Date.now(), timeZone) / 60_000),
  });
  const { t, locale, setLocale } = useI18n();
  const [tab, setTab] = useState<Tab>((initialTab as Tab | undefined) ?? "general");
  const [capture, setCapture] = useState<HotkeyAction | null>(null);
  const [draftPresets, setDraftPresets] = useState(presets.map(String));
  const [confirmReset, setConfirmReset] = useState(false);
  const words = { click: t("hotkeys.mouse.click"), dblclick: t("hotkeys.mouse.dblclick"), rightclick: t("hotkeys.mouse.rightclick") };
  const clash = conflicts(bindings);

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (capture) {
        e.preventDefault(); e.stopPropagation();
        if (e.code === "Escape") { setCapture(null); return; }
        // a grid key is held while clicking: the key alone, no modifiers
        const b = GRID_ACTIONS.has(capture) ? (keyBinding({ ...e, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, code: e.code }) ) : keyBinding(e);
        if (b) { onBindings({ ...bindings, [capture]: b }); setCapture(null); }
        return;
      }
      if (e.code === "Escape") { if (capture) setCapture(null); else onClose(); }
    };
    window.addEventListener("keydown", k, true);
    return () => window.removeEventListener("keydown", k, true);
  }, [capture, bindings, onBindings, onClose]);

  // a click waits: the first click of a double click must not be taken as the binding
  const clickWait = useRef<number | null>(null);
  const mouseCapture = (trigger: "dblclick" | "click" | "rightclick") => (e: RMouseEvent) => {
    if (!capture || !MOUSE_ACTIONS.has(capture)) return;
    e.preventDefault();
    const b = mouseBinding(e, trigger);
    if (clickWait.current !== null) { clearTimeout(clickWait.current); clickWait.current = null; }
    if (trigger === "click" && !(e.altKey || e.ctrlKey || e.shiftKey)) return; // a plain click is for normal use
    const who = capture;
    if (trigger === "click") { clickWait.current = window.setTimeout(() => { clickWait.current = null; onBindings({ ...bindings, [who]: b }); setCapture(null); }, 320); return; }
    onBindings({ ...bindings, [who]: b });
    setCapture(null);
  };
  /** Pick the binding from two lists: modifier keys and mouse button (no capture needed). */
  const setMouse = (a: HotkeyAction, mods: string, trigger: string) => {
    if (!mouseAllowed(mods, trigger)) return;
    onBindings({ ...bindings, [a]: mods ? `${mods}+${trigger}` : trigger });
  };

  const savePresets = () => {
    const v = draftPresets.map((x) => +x.replace(",", "."));
    if (v.every((x) => x > 0 && x <= 10_000_000)) onPresets(v);
    else setDraftPresets(presets.map(String));
  };

  const tabs: [Tab, string][] = [["general", t("settings.tab.general")], ["trading", t("settings.tab.trading")], ["risk", t("settings.tab.risk")], ["hotkeys", t("hotkeys.title")], ["data", t("settings.tab.data")], ["storage", t("settings.tab.storage")], ["demo", t("settings.tab.demo")]];
  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal" role="dialog" aria-modal="true" aria-label={t("settings.title")}>
        <div className="modal-head"><h2>{t("settings.title")}</h2><button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button></div>
        <div className="modal-body">
          <div className="modal-tabs" role="tablist">
            {tabs.map(([k, label]) => <button key={k} type="button" role="tab" aria-selected={tab === k} className={tab === k ? "on" : ""} onClick={() => { setTab(k); setCapture(null); }}>{label}</button>)}
          </div>
          <div className="modal-pane">
            {tab === "general" && (
              <div className="form">
                <label>{t("settings.language")}
                  <select value={locale} onChange={(e) => setLocale(e.target.value as Locale)}>{LOCALES.map((l) => <option key={l} value={l}>{LOCALE_LABELS[l]}</option>)}</select>
                </label>
                {onMarket && <label>{t("mode.market")}
                  <select name="market" value={market ?? "spot"} onChange={(e) => onMarket(e.target.value as Market)}>
                    <option value="spot">{t("market.spot")}</option><option value="futures">{t("mode.futures")}</option>
                  </select>
                  <span className="muted small">{t("futures.settings_help")}</span>
                </label>}
                <label>{t("settings.theme")}
                  <select className="theme-select" value={themeSetting} onChange={(e) => onTheme(e.target.value as ThemeSetting)}>
                    {(["dark", "light", "system"] as const).map((th) => <option key={th} value={th}>{t(`settings.theme.${th}`)}</option>)}
                  </select>
                </label>
              </div>
            )}
            {tab === "trading" && (
              <div className="form">
                <p className="muted small">{t("settings.presets_hint")}</p>
                <label className="check"><input type="checkbox" checked={!!demo?.merge_positions} onChange={(e) => onMergeMode(e.target.checked)} /> {t("settings.merge_positions")}</label>
                <p className="muted small">{t("settings.merge_hint")}</p>
                <div className="preset-edit">
                  {draftPresets.map((v, i) => <input key={i} inputMode="decimal" aria-label={t("settings.preset", { n: i + 1 })} value={v}
                    onChange={(e) => setDraftPresets((d) => d.map((x, j) => (j === i ? e.target.value : x)))} onBlur={savePresets} />)}
                </div>
              </div>
            )}
            {tab === "risk" && (
              <div className="form">
                <p className="muted small">{t("risk.help")}</p>
                <label>{t("risk.max_order", { asset: demo?.start.asset ?? "USD" })}<input inputMode="decimal" name="max-order" value={maxOrder} placeholder={t("risk.off")} onChange={(e) => setMaxOrder(e.target.value)} /></label>
                <label>{t("risk.max_loss", { asset: demo?.start.asset ?? "USD" })}<input inputMode="decimal" name="max-loss" value={maxLoss} placeholder={t("risk.off")} onChange={(e) => setMaxLoss(e.target.value)} /></label>
                <label>{t("risk.max_positions")}<input inputMode="numeric" name="max-positions" value={maxPos} placeholder={t("risk.off")} onChange={(e) => setMaxPos(e.target.value.replace(/\D/g, ""))} /></label>
                <label>{t("risk.dup_ms")}<input inputMode="numeric" name="dup-ms" value={dup} onChange={(e) => setDup(e.target.value.replace(/\D/g, ""))} /></label>
                <div className="row"><button type="button" className="primary" onClick={saveRisk}>{t("risk.save")}</button></div>
              </div>
            )}
            {tab === "data" && (
              <div className="form">
                <label className="check"><input type="checkbox" checked={recordOn} onChange={(e) => onRecord(e.target.checked)} /> {t("record.on")}</label>
                <p className="muted small">{t("record.help")}</p>
                <label className="check"><input type="checkbox" checked={recordFav} onChange={(e) => onRecordFav?.(e.target.checked)} /> {t("record.fav")}</label>
                <p className="muted small">{t("record.fav_help")}</p>
                <label>{t("ticks.history")}
                  <select name="tick-history" value={tickHistory} onChange={(e) => onTickHistory?.(+e.target.value)}>
                    {[10_000, 50_000, 100_000, 200_000].map((n) => <option key={n} value={n}>{n / 1000}k</option>)}
                  </select>
                </label>
                <p className="muted small">{t("ticks.history_help")}</p>
                <label>{t("record.keep_days")}
                  <input inputMode="numeric" name="keep-days" defaultValue={String(keepDays)} key={`keep${keepDays}`}
                    onBlur={(e) => { const v = +e.target.value.replace(/\D/g, ""); if (Number.isInteger(v) && v >= 0 && v <= 3650 && e.target.value.trim() !== "") onKeepDays?.(v); else e.target.value = String(keepDays); }} />
                </label>
                {rec && <p className="small">{t("record.size", { mb: (rec.bytes / 1_048_576).toFixed(1) })}<br /><span className="muted mono">{rec.dir}</span></p>}
                <h4>{t("journal.title")}</h4>
                <p className="muted small">{t("journal.help")}</p>
                {rec?.journal_dir && <p className="small journal-info">{t("record.size", { mb: ((rec.journal_bytes ?? 0) / 1_048_576).toFixed(2) })}<br /><span className="muted mono">{rec.journal_dir}</span></p>}
              </div>
            )}
            {tab === "storage" && <StoragePane />}
            {tab === "hotkeys" && (
              <div className="hk">
                <p className="muted small">{t("hotkeys.help")}</p>
                <table className="tbl">
                  <tbody>{ACTIONS.map((a) => (
                    <tr key={a} className={clash.has(a) ? "clash" : ""}>
                      <td>{t(`hotkeys.action.${a}`)}</td>
                      <td className="r">
                        {MOUSE_ACTIONS.has(a) && capture !== a && (() => {
                          const cur = splitMouse(bindings[a]);
                          const mods = cur?.[0] ?? "", trig = cur?.[1] ?? "";
                          return (
                            <span className="hk-pick">
                              <select aria-label={t("hotkeys.pick_mods")} value={cur ? mods : "key"} onChange={(e) => { if (e.target.value !== "key") setMouse(a, e.target.value, trig || "dblclick"); }}>
                                {MOD_CHOICES.map((m) => <option key={m} value={m}>{m ? bindingLabel(`${m}+click`, words).replace(/ \+ [^+]+$/, "") : t("hotkeys.no_mods")}</option>)}
                                {!cur && <option value="key">{t("hotkeys.keyboard")}</option>}
                              </select>
                              <select aria-label={t("hotkeys.pick_mouse")} value={cur ? trig : "key"} onChange={(e) => { if (e.target.value !== "key") setMouse(a, mods, e.target.value); }}>
                                {MOUSE_TRIGGERS.map((m) => <option key={m} value={m} disabled={!mouseAllowed(mods, m)}>{words[m]}</option>)}
                                {!cur && <option value="key">{bindingLabel(bindings[a], words)}</option>}
                              </select>
                            </span>);
                        })()}
                        {!MOUSE_ACTIONS.has(a) && capture === a
                          ? <span className="capture" tabIndex={0} onClick={mouseCapture("click")} onDoubleClick={mouseCapture("dblclick")} onContextMenu={mouseCapture("rightclick")}>
                              {MOUSE_ACTIONS.has(a) ? t("hotkeys.capture_mouse") : t("hotkeys.capture_key")}
                            </span>
                          : !MOUSE_ACTIONS.has(a) && <kbd>{bindingLabel(bindings[a], words)}{GRID_ACTIONS.has(a) ? ` + ${words.click}` : ""}</kbd>}
                        {MOUSE_ACTIONS.has(a) && capture === a && <span className="capture" tabIndex={0} onClick={mouseCapture("click")} onDoubleClick={mouseCapture("dblclick")} onContextMenu={mouseCapture("rightclick")}>{t("hotkeys.capture_mouse")}</span>}
                      </td>
                      <td className="r"><button type="button" className="ghost small" onClick={() => setCapture(capture === a ? null : a)}>{capture === a ? t("hotkeys.cancel") : MOUSE_ACTIONS.has(a) ? t("hotkeys.capture") : t("hotkeys.change")}</button></td>
                    </tr>))}</tbody>
                </table>
                {clash.size > 0 && <p className="bad small">{t("hotkeys.conflict")}</p>}
                <button type="button" className="ghost small" onClick={() => onBindings({ ...DEFAULT_BINDINGS })}>{t("hotkeys.reset")}</button>
              </div>
            )}
            {tab === "demo" && demo && (
              <div className="form">
                <p>{t("settings.demo_start", { amount: fmtMoney(locale, demo.start.amount, "0.01"), asset: demo.start.asset })}</p>
                <p className="muted small">{t("demo.fees", { maker: `${+demo.fees.maker * 100}%`, taker: `${+demo.fees.taker * 100}%` })}</p>
                {confirmReset
                  ? <div className="row"><span className="small">{t("demo.reset_confirm", { amount: fmtMoney(locale, demo.start.amount, "0.01"), asset: demo.start.asset })}</span>
                      <button type="button" className="ghost small bad" onClick={() => { setConfirmReset(false); onDemoReset(); }}>{t("demo.reset_yes")}</button>
                      <button type="button" className="ghost small" onClick={() => setConfirmReset(false)}>{t("demo.reset_no")}</button></div>
                  : <button type="button" className="ghost small" onClick={() => setConfirmReset(true)}>{t("demo.reset")}</button>}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
