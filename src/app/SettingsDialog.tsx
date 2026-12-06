// Settings window (☰ in the top-left corner): General, Trading, Hotkeys, Demo account.
import { ExchangePane } from "./ExchangePane.tsx";
import { NotifyPane } from "./NotifyPane.tsx";
import type { Market } from "./feed.ts";
import { useEffect, useState, type MouseEvent as RMouseEvent, useRef } from "react";
import { useI18n } from "./i18n.tsx";
import { LOCALES, LOCALE_LABELS, type Locale } from "../blocks/localization/index.ts";
import { ACTIONS, GRID_ACTIONS, MOUSE_ACTIONS, MOD_CHOICES, MOUSE_TRIGGERS, DEFAULT_BINDINGS, bindingLabel, conflicts, keyBinding, mouseAllowed, mouseBinding, splitMouse, type Bindings, type HotkeyAction } from "./hotkeys.ts";
import type { ThemeSetting } from "./theme.ts";
import type { DemoState } from "./demo.ts";
import { fmtMoney } from "./demo-logic.ts";
import { invoke } from "@tauri-apps/api/core";
import { recordApi } from "./demo.ts";
import { StoragePane } from "./StoragePane.tsx";
import { tzOffsetMs } from "./sessions.ts";
import { DEFAULT_MARK_STYLE, type MarkStyle } from "./chartTrade.ts";

type Tab = "general" | "trading" | "risk" | "hotkeys" | "notify" | "data" | "storage" | "demo" | "exchange";

interface Props {
  onClose: () => void;
  /** this window's venue: the «Биржи» tab (Coinbase keys and real account) is Coinbase's for now */
  venue?: string;
  themeSetting: ThemeSetting; onTheme: (t: ThemeSetting) => void;
  presets: number[]; onPresets: (p: number[]) => void;
  /** futures: the contract buttons */
  futPresets?: number[]; onFutPresets?: (p: number[]) => void;
  bindings: Bindings; onBindings: (b: Bindings) => void;
  demo: DemoState | null; onDemoReset: () => void;
  onMergeMode: (on: boolean) => void;
  timeZone: string;
  onRisk: (r: { maxOrder: string; maxLoss: string; maxPositions: number; dupMs: number; dayOffsetMin: number }) => void;
  recordOn: boolean; onRecord: (on: boolean) => void;
  recordFav?: boolean; onRecordFav?: (on: boolean) => void;
  recordFilters?: boolean; onRecordFilters?: (on: boolean) => void;
  tickHistory?: number; onTickHistory?: (n: number) => void;
  initialTab?: string;
  keepDays?: number; onKeepDays?: (days: number) => void;
  /** spot or futures (the same switch as in the header) */
  market?: Market; onMarket?: (m: Market) => void;
  /** how own trades look on the charts */
  markStyle?: MarkStyle; onMarkStyle?: (s: MarkStyle) => void;
}

export function SettingsDialog({ onClose, venue = "coinbase", themeSetting, onTheme, presets, onPresets, futPresets = [1, 2, 5, 10], onFutPresets, bindings, onBindings, demo, onDemoReset, onMergeMode, timeZone, onRisk, recordOn, onRecord, recordFav = true, onRecordFav, recordFilters = false, onRecordFilters, tickHistory = 50_000, onTickHistory, initialTab, keepDays = 30, onKeepDays, market, onMarket, markStyle, onMarkStyle }: Props) {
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
  const [draftFut, setDraftFut] = useState(futPresets.map(String));
  const saveFut = () => {
    const v = draftFut.map((x) => Math.round(+x.replace(",", ".")));
    if (v.every((x) => Number.isInteger(x) && x >= 1 && x <= 100_000)) onFutPresets?.(v);
    else setDraftFut(futPresets.map(String));
  };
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

  const tabs: [Tab, string][] = [["general", t("settings.tab.general")], ["trading", t("settings.tab.trading")], ["risk", t("settings.tab.risk")], ["hotkeys", t("hotkeys.title")], ["notify", t("notify.title")], ["data", t("settings.tab.data")], ["storage", t("settings.tab.storage")], ["demo", t("settings.tab.demo")], ...(venue === "coinbase" || venue === "kraken" ? [["exchange", t("cb.tab")] as [Tab, string]] : [])];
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
                {onMarkStyle && <MarkStylePane value={markStyle ?? DEFAULT_MARK_STYLE} onChange={onMarkStyle} />}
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
                <p className="muted small">{t("settings.fut_presets_hint")}</p>
                <div className="preset-edit fut-preset-edit">
                  {draftFut.map((v, i) => <input key={i} name={`fut-preset-${i}`} inputMode="numeric" aria-label={t("settings.fut_preset", { n: i + 1 })} value={v}
                    onChange={(e) => setDraftFut((d) => d.map((x, j) => (j === i ? e.target.value : x)))} onBlur={saveFut} />)}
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
                <AlgoLimitsForm />
              </div>
            )}
            {tab === "data" && (
              <div className="form">
                <label className="check"><input type="checkbox" checked={recordOn} onChange={(e) => onRecord(e.target.checked)} /> {t("record.on")}</label>
                <p className="muted small">{t("record.help")}</p>
                <label className="check"><input type="checkbox" checked={recordFav} onChange={(e) => onRecordFav?.(e.target.checked)} /> {t("record.fav")}</label>
                <label className="check"><input type="checkbox" name="record-filters" checked={recordFilters} onChange={(e) => onRecordFilters?.(e.target.checked)} /> {t("record.filters")}</label>
                <p className="muted small">{t("record.filters_help")}</p>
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
            {tab === "notify" && <NotifyPane />}
            {tab === "exchange" && <ExchangePane venue={venue} />}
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
                <p className="muted small">{t("demo.fees", { maker: `${+(+demo.fees.maker * 100).toFixed(4)}%`, taker: `${+(+demo.fees.taker * 100).toFixed(4)}%` })}</p>
                <DemoFeesForm maker={+demo.fees.maker * 100} taker={+demo.fees.taker * 100} />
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

/** «Мои сделки на графике»: colours of the entry and exit marks, their size, the position zone, how far back, whose trades. */
function MarkStylePane({ value: v, onChange }: { value: MarkStyle; onChange: (s: MarkStyle) => void }) {
  const { t } = useI18n();
  const set = (p: Partial<MarkStyle>) => onChange({ ...v, ...p });
  return (
    <fieldset className="mark-style">
      <legend>{t("marks.title")}</legend>
      <p className="muted small">{t("marks.help")}</p>
      <div className="row wrap">
        <label className="small">{t("marks.in_color")}<input type="color" name="mark-in" value={v.inColor} onChange={(e) => set({ inColor: e.target.value })} /></label>
        <label className="small">{t("marks.out_color")}<input type="color" name="mark-out" value={v.outColor} onChange={(e) => set({ outColor: e.target.value })} /></label>
        <label className="small">{t("marks.size")}
          <select name="mark-size" value={v.size} onChange={(e) => set({ size: +e.target.value })}>{[1, 1.5, 2, 2.5].map((x) => <option key={x} value={x}>{t(`marks.size.${String(x).replace(".", "_")}`)}</option>)}</select>
        </label>
        <label className="small">{t("marks.hours")}
          <select name="mark-hours" value={v.hours} onChange={(e) => set({ hours: +e.target.value })}>{[1, 6, 24, 72, 168].map((x) => <option key={x} value={x}>{t(`marks.hours.${x}`)}</option>)}</select>
        </label>
        <label className="small">{t("marks.who")}
          <select name="mark-who" value={v.who} onChange={(e) => set({ who: e.target.value as MarkStyle["who"] })}>{(["all", "manual", "strategies"] as const).map((x) => <option key={x} value={x}>{t(`marks.who.${x}`)}</option>)}</select>
        </label>
        <label className="check small"><input type="checkbox" name="mark-zone" checked={v.zone} onChange={(e) => set({ zone: e.target.checked })} /> {t("marks.zone")}</label>
        <button type="button" className="ghost small" onClick={() => onChange({ ...DEFAULT_MARK_STYLE })}>{t("marks.reset")}</button>
      </div>
    </fieldset>
  );
}

/** «Лимиты алгоритмов» (owner 2026-11-28): the strategies have no loss limits of their own any more — these are common to
 * every strategy. 0 or empty = off. */
interface AlgoLimits { strat_day_loss: number; strat_streak: number; all_day_loss: number; all_streak: number; max_positions: number; per_strategy: number; loss_pause_min: number; per_coin: number; coin_day: number; max_spread: number }
const ALGO_KEYS: (keyof AlgoLimits)[] = ["strat_day_loss", "strat_streak", "per_strategy", "loss_pause_min", "coin_day", "per_coin", "max_spread", "all_day_loss", "all_streak", "max_positions"];
function AlgoLimitsForm() {
  const { t } = useI18n();
  const [v, setV] = useState<Record<keyof AlgoLimits, string> | null>(null);
  const [stop, setStop] = useState("");
  const [msg, setMsg] = useState("");
  const apply = (r: string) => {
    const j = JSON.parse(r) as { limits: AlgoLimits; all_stop: string };
    setV(Object.fromEntries(ALGO_KEYS.map((k) => [k, j.limits[k] ? String(j.limits[k]) : ""])) as Record<keyof AlgoLimits, string>);
    setStop(j.all_stop);
  };
  useEffect(() => { invoke<string>("algo_limits_get").then(apply).catch((e) => setMsg(String(e))); }, []);
  if (!v) return msg ? <p className="small down">{msg}</p> : null;
  const save = () => {
    const out = Object.fromEntries(ALGO_KEYS.map((k) => [k, Math.max(0, +v[k].replace(",", ".") || 0)]));
    invoke<string>("algo_limits_set", { limits: JSON.stringify(out) }).then((r) => { apply(r); setMsg(t("algo_limits.saved")); }).catch((e) => setMsg(String(e)));
  };
  return (
    <div className="form algo-limits">
      <h3>{t("algo_limits.title")}</h3>
      <p className="muted small">{t("algo_limits.help")}</p>
      {stop && <p className="small down algo-stop">⛔ {t(`algo_limits.stop.${stop}`)}</p>}
      {ALGO_KEYS.map((k) => (
        <label key={k} title={t(`algo_limits.h.${k}`)}>{t(`algo_limits.${k}`)}
          <input name={`algo-${k}`} inputMode="decimal" value={v[k]} placeholder={t("risk.off")} onChange={(e) => setV({ ...v, [k]: e.target.value.replace(/[^\d.,]/g, "") })} />
        </label>
      ))}
      <div className="row"><button type="button" className="primary algo-limits-save" onClick={save}>{t("algo_limits.save")}</button>{msg && <span className="small muted">{msg}</span>}</div>
    </div>
  );
}

/** Fees of exchanges for the demo account (owner 2026-11-30): name key, maker %, taker %. Coinbase US (since 2026-09-16)
 * and Kraken Pro schedules. */
export const FEE_PRESETS: [string, number, number][] = [
  ["cb_intro", 0.5, 0.9], ["cb_adv1", 0.35, 0.75], ["cb_adv2", 0.15, 0.3], ["cb_adv3", 0.1, 0.15],
  ["kr_spot1", 0.4, 0.8], ["kr_spot2", 0.3, 0.6], ["kr_spot3", 0.22, 0.38], ["kr_spot5", 0.15, 0.3],
  ["kr_fut1", 0.02, 0.05], ["kr_fut5", 0.01, 0.03],
];
/** «Настройка демо-торговли»: which fees the demo account charges — an exchange's level or own numbers. */
function DemoFeesForm({ maker, taker }: { maker: number; taker: number }) {
  const { t } = useI18n();
  const [m, setM] = useState(String(+maker.toFixed(4)));
  const [tk, setTk] = useState(String(+taker.toFixed(4)));
  const [msg, setMsg] = useState("");
  const preset = FEE_PRESETS.find(([, a, b]) => Math.abs(a - +m) < 1e-9 && Math.abs(b - +tk) < 1e-9)?.[0] ?? "";
  const save = () => {
    const a = +m.replace(",", "."), b = +tk.replace(",", ".");
    if (!Number.isFinite(a) || !Number.isFinite(b) || a < 0 || b < 0 || a > 5 || b > 5) { setMsg(t("demo.fees_bad")); return; }
    invoke<string>("demo_set_fees", { maker: a, taker: b }).then(() => setMsg(t("demo.fees_saved"))).catch((e) => setMsg(String(e)));
  };
  return (
    <fieldset className="demo-fees">
      <legend>{t("demo.fees_title")}</legend>
      <label title={t("demo.fees_hint")}>{t("demo.fees_preset")}
        <select name="demo-fees-preset" value={preset} onChange={(e) => { const p = FEE_PRESETS.find((x) => x[0] === e.target.value); if (p) { setM(String(p[1])); setTk(String(p[2])); setMsg(""); } }}>
          <option value="">{t("demo.fees_own")}</option>
          {FEE_PRESETS.map(([k, a, b]) => <option key={k} value={k}>{t(`demo.fees_p.${k}`)} — {a} % / {b} %</option>)}
        </select>
      </label>
      <label>{t("demo.fees_maker")} <input name="demo-fee-maker" inputMode="decimal" value={m} onChange={(e) => setM(e.target.value)} /> %</label>
      <label>{t("demo.fees_taker")} <input name="demo-fee-taker" inputMode="decimal" value={tk} onChange={(e) => setTk(e.target.value)} /> %</label>
      <button type="button" className="ghost small demo-fees-save" onClick={save}>{t("demo.fees_apply")}</button>
      {msg && <span className="muted small">{msg}</span>}
    </fieldset>
  );
}
