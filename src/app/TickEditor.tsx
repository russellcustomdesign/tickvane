// Settings tabs of tick strategies: Main, Buy, Sell, Stops, Strategy. Several selected
// strategies of one type are edited together: a field shows the common value, empty where they differ.
// A changed, not yet saved value is marked ** (like the original). Hovering a field shows its help below.
import { useState } from "react";
import { useI18n } from "./i18n.tsx";
import { TICK_TABS, changedKeys, common, paramsIn, type TickDoc, type TickParam, type TickVal } from "./tick-logic.ts";
import type { TickSlot } from "./strategies.ts";
import { reasonText } from "./report-logic.ts";
import { ALL_FILTER_FIELDS, EXT_FIELDS, PAT_FIELDS, hintKey, parseAmount } from "./market-logic.ts";
import { gateConds, gateSaved, setGateCond, type GateCond } from "./tick-logic.ts";

/** Field groups of the «Фильтры» tab (the market-analysis numbers). */
const GATE_GROUPS: [string, readonly string[]][] = [
  ["base", ALL_FILTER_FIELDS.filter((f) => !(EXT_FIELDS as readonly string[]).includes(f))],
  ["flow", ["dlt1m", "dlt5m", "dlt1h", "dlt4h", "bsh1m", "bsh5m", "bsh1h", "cdiv1h", "abs5m", "whl5m", "tps1m"]],
  ["vol", ["chg1m", "chg5m", "chg1h", "spr", "sprx", "atr5m", "rv1h", "sqz", "vwap", "poc"]],
  ["link", ["corr1h", "beta1h", "rs1h", "brd1h"]],
  ["fut", ["fund", "basis", "oi", "oi1h"]],
  ["book", ["dep05b", "dep05a", "bimb1"]],
  ["pat", PAT_FIELDS],
];

/** «Фильтры»: saved market-analysis filters (all must pass) and the strategy's own conditions on every field. */
function GateTab({ conds, saved, filters, onConds, onSaved }: { conds: GateCond[]; saved: string[]; filters: { id: string; name: string }[]; onConds: (c: GateCond[]) => void; onSaved: (s: string[]) => void }) {
  const { t } = useI18n();
  const [vals, setVals] = useState<Record<string, string>>({});
  const on = new Map(conds.map((c) => [c.f, c]));
  return (
    <div className="gate">
      <p className="muted small">{t("tick.gate.help")}</p>
      <div className="gate-saved">
        <b className="small">{t("tick.gate.saved")}</b>
        {saved.map((id) => <span key={id} className="chip small gate-chip">{filters.find((f) => f.id === id)?.name ?? `${id} (${t("tick.filter_missing")})`}
          <button type="button" className="ghost small" aria-label="×" onClick={() => onSaved(saved.filter((x) => x !== id))}>×</button></span>)}
        <select name="gate-add" value="" onChange={(e) => { if (e.target.value) onSaved([...saved, e.target.value]); }}>
          <option value="">＋ {t("tick.gate.add")}</option>
          {filters.filter((f) => !saved.includes(f.id)).map((f) => <option key={f.id} value={f.id}>{f.name}</option>)}
        </select>
      </div>
      <b className="small">{t("tick.gate.own")} ({conds.length})</b>
      {GATE_GROUPS.map(([g, fields]) => (
        <details key={g} className="gate-group" open={g === "base" || fields.some((f) => on.has(f))}>
          <summary className="small">{t(`scan.cols.${g === "base" ? "base" : g}`)} <span className="muted">({fields.filter((f) => on.has(f)).length})</span></summary>
          {fields.map((f) => {
            const c = on.get(f);
            const txt = vals[f] ?? (c ? String(c.v) : "");
            return (
              <div key={f} className={`row gate-row ${c ? "on" : ""}`} title={t(hintKey(f))}>
                <label className="check small"><input type="checkbox" name={`gate-${f}`} checked={!!c} onChange={(e) => {
                  const v = parseAmount(txt);
                  onConds(setGateCond(conds, f, e.target.checked ? { f, op: c?.op ?? ">", v: Number.isFinite(v) ? v : 0 } : null));
                }} /> {t(`scan.f.field.${f}`)}</label>
                <select aria-label={t("scan.f.op")} value={c?.op ?? ">"} disabled={!c} onChange={(e) => c && onConds(setGateCond(conds, f, { ...c, op: e.target.value as ">" | "<" }))}>
                  <option value=">">{t("scan.f.gt")}</option><option value="<">{t("scan.f.lt")}</option>
                </select>
                <input className={`gate-v ${txt && !Number.isFinite(parseAmount(txt)) ? "bad" : ""}`} name={`gate-v-${f}`} inputMode="decimal" value={txt} placeholder="0"
                  onChange={(e) => setVals({ ...vals, [f]: e.target.value })}
                  onBlur={() => { const v = parseAmount(txt); if (c && Number.isFinite(v) && v !== c.v) onConds(setGateCond(conds, f, { ...c, v })); }} />
              </div>
            );
          })}
        </details>
      ))}
    </div>
  );
}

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
          {/* owner 2026-12-05: trade only USD pairs — «все пары USDC» is not offered (a strategy that has it keeps it) */}
          {p.opts?.filter((o) => !(p.key === "pairs" && o === "usdc" && v !== "usdc")).map((o) => <option key={o} value={o}>{t(`tick.c.${p.key}.${o}`)}</option>)}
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
        {tab === "filters" ? <GateTab conds={gateConds(common(docs, "flt_conds"))} saved={gateSaved(common(docs, "flt_saved"))} filters={filters}
          onConds={(c) => onChange("flt_conds", c.length ? JSON.stringify(c) : "")} onSaved={(s) => onChange("flt_saved", s.join(","))} /> : params.map(field)}
        {tab === "filters" && params.filter((x) => x.key === "flt_cancel").map(field)}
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
