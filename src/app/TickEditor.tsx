// Settings tabs of tick strategies: Main, Buy, Sell, Stops, Strategy. Several selected
// strategies of one type are edited together: a field shows the common value, empty where they differ.
// A changed, not yet saved value is marked ** (like the original). Hovering a field shows its help below.
import { useState } from "react";
import { useI18n } from "./i18n.tsx";
import { TICK_TABS, changedKeys, common, paramsIn, type TickDoc, type TickParam, type TickVal } from "./tick-logic.ts";
import type { TickSlot } from "./strategies.ts";
import { reasonText } from "./report-logic.ts";

interface Props {
  docs: TickDoc[];
  saved: (id: string) => TickDoc | undefined;
  /** strategies to pick from (combo start / end) */
  others: { id: string; name: string }[];
  /** market-analysis filters («Пары: из фильтра») */
  filters?: { id: string; name: string }[];
  onChange: (key: string, v: TickVal) => void;
  onMeta: (k: "name" | "description", v: string) => void;
  onHint: (text: string) => void;
  slots: TickSlot[];
  timeZone: string;
}

export function TickEditor({ docs, saved, others, filters = [], onChange, onMeta, onHint, slots, timeZone }: Props) {
  const { t, locale } = useI18n();
  const [tab, setTab] = useState("main");
  const d = docs[0];
  if (!d) return null;
  const changed = new Set(docs.flatMap((x) => changedKeys(x, saved(x.id))));
  const multi = docs.length > 1;
  const label = (k: string) => `${t(`tick.p.${k}`)}${changed.has(k) ? " **" : ""}`;
  const hint = (k: string) => () => onHint(t(`tick.h.${k}`));
  const field = (p: TickParam) => {
    const v = common(docs, p.key);
    const id = `tp-${p.key}`;
    let input;
    if (p.kind === "bool") {
      input = <input id={id} type="checkbox" name={id} checked={v === true} ref={(el) => { if (el) el.indeterminate = v === undefined; }} onChange={(e) => onChange(p.key, e.target.checked)} />;
      return <label key={p.key} className="check tick-field" onMouseEnter={hint(p.key)} onFocus={hint(p.key)}>{input} {label(p.key)}</label>;
    }
    if (p.kind === "choice") {
      input = (
        <select id={id} name={id} value={v === undefined ? "" : String(v)} onChange={(e) => onChange(p.key, e.target.value)}>
          {v === undefined && <option value="">…</option>}
          {p.opts?.map((o) => <option key={o} value={o}>{t(`tick.c.${p.key}.${o}`)}</option>)}
        </select>
      );
    } else if (p.key === "pairs_filter") {
      input = (
        <select id={id} name={id} value={v === undefined ? "" : String(v)} onChange={(e) => onChange(p.key, e.target.value)}>
          <option value="">—</option>
          {filters.map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
          {v !== undefined && String(v) && !filters.some((o) => o.id === String(v)) && <option value={String(v)}>{String(v)} ({t("tick.filter_missing")})</option>}
        </select>
      );
    } else if (p.kind === "strat") {
      input = (
        <select id={id} name={id} value={v === undefined ? "" : String(v)} onChange={(e) => onChange(p.key, e.target.value)}>
          <option value="">—</option>
          {others.map((o) => <option key={o.id} value={o.id}>{o.name || o.id}</option>)}
        </select>
      );
    } else {
      const text = v === undefined ? "" : String(v);
      const wide = p.kind === "text";
      input = <input id={id} name={id} className={wide ? "wide mono" : ""} inputMode={p.kind === "num" ? "decimal" : undefined} defaultValue={text} key={`${d.id}|${docs.length}|${text}`}
        placeholder={v === undefined ? "…" : ""} spellCheck={false} onBlur={(e) => { if (e.target.value !== text && !(v === undefined && !e.target.value)) onChange(p.key, p.kind === "num" ? e.target.value : e.target.value); }} />;
    }
    return <label key={p.key} className={`tick-field ${p.kind === "text" ? "wide" : ""}`} htmlFor={id} onMouseEnter={hint(p.key)} onFocus={hint(p.key)}>{label(p.key)}{input}</label>;
  };
  const params = paramsIn(d.type, tab);
  const mySlots = multi ? [] : slots.filter((s) => s.id === d.id);
  const tm = (ms: number) => new Date(ms).toLocaleTimeString(locale, { timeZone });
  return (
    <div className="tick-editor">
      <div className="tick-tabs" role="tablist">
        {TICK_TABS.map((x) => <button key={x} type="button" role="tab" aria-selected={tab === x} className={tab === x ? "on" : ""} onClick={() => setTab(x)}>{t(`tick.tab.${x}`)}</button>)}
      </div>
      <div className="tick-fields">
        {tab === "main" && !multi && <>
          <label className="tick-field wide" onMouseEnter={() => onHint(t("tick.h.name"))}>{label("name")}<input name="tick-name" value={d.name} onChange={(e) => onMeta("name", e.target.value.slice(0, 80))} /></label>
          <p className="muted small tick-type">{t(`tick.type.${d.type}`)} — {t(`tick.type.${d.type}.desc`)}</p>
        </>}
        {params.map(field)}
        {tab === "main" && !multi && <label className="tick-field wide" onMouseEnter={() => onHint(t("tick.h.description"))}>{label("description")}
          <textarea name="tick-desc" rows={3} value={d.description} onChange={(e) => onMeta("description", e.target.value.slice(0, 4000))} /></label>}
        {tab === "strategy" && params.length === 0 && <p className="muted small">{t("tick.no_own_params")}</p>}
      </div>
      {mySlots.length > 0 && (
        <div className="tick-live small">
          <b>{t("tick.live")}</b> <span className="muted">{t("view.tick_pairs", { n: mySlots.length, live: mySlots.filter((x) => x.last_trade > 0 && Date.now() - x.last_trade < 120_000).length, warm: mySlots.filter((x) => x.warm).length })}</span>
          <ul>{mySlots.slice().sort((a, b) => b.note_at - a.note_at).slice(0, 12).map((s) => (
            <li key={s.product}><span className="mono">{s.product}</span> · {s.waiting ? t(`tick.wait.${s.waiting}`) : t("tick.wait.none")}{s.last_trade === 0 ? <span className="muted"> · {t("view.no_trades")}</span> : null}
              {s.note && <> · <span className="muted">{tm(s.note_at)} {reasonText(s.note, t)}</span></>}
            </li>
          ))}</ul>
          {mySlots.length > 12 && <p className="muted">{t("tick.more_pairs", { n: mySlots.length - 12 })}</p>}
        </div>
      )}
    </div>
  );
}
