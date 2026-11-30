// The «Визуальные стратегии» window in the chart header (owner 2026-11-26): choose up to 8 pattern groups and the
// timeframes; the list shows what was found, nearest first, with the reasons (click a row).
import { useEffect, useRef, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { KIND_COLOR, MAX_VISUAL, VISUAL_KINDS, VISUAL_TFS, barsOf, tfLabel, tfsOf, whyText, type Pattern, type VisualKind, type VisualPrefs } from "./visual.ts";

interface Props { prefs: VisualPrefs; onPrefs: (p: VisualPrefs) => void; patterns: Pattern[]; errors: string[]; loading: boolean }

export function VisualPicker({ prefs, onPrefs, patterns, errors, loading }: Props) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [why, setWhy] = useState<number | null>(null);
  // the window floats over the page (the chart panel clips its children), under the button
  const [at, setAt] = useState<{ left: number; top: number } | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const k = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    const m = (e: MouseEvent) => { if (box.current && !box.current.contains(e.target as Node)) setOpen(false); };
    window.addEventListener("keydown", k); window.addEventListener("mousedown", m);
    return () => { window.removeEventListener("keydown", k); window.removeEventListener("mousedown", m); };
  }, [open]);
  const toggle = (k: VisualKind) => {
    const on = prefs.kinds.includes(k);
    if (!on && prefs.kinds.length >= MAX_VISUAL) return;
    onPrefs({ ...prefs, kinds: on ? prefs.kinds.filter((x) => x !== k) : [...prefs.kinds, k] });
  };
  // each strategy: its own timeframes (at least one) and how many candles it reads
  const tfToggle = (k: VisualKind, tf: number) => {
    const cur = tfsOf(prefs, k);
    const next = cur.includes(tf) ? cur.filter((x) => x !== tf) : [...cur, tf].sort((a, b) => a - b);
    if (next.length) onPrefs({ ...prefs, tf: { ...prefs.tf, [k]: next } });
  };
  const setBars = (k: VisualKind, v: number) => {
    if (!Number.isFinite(v)) return;
    onPrefs({ ...prefs, bars: { ...prefs.bars, [k]: Math.max(30, Math.min(1000, Math.round(v))) } });
  };
  const list = [...patterns].sort((a, b) => Math.abs(a.dist) - Math.abs(b.dist));
  return (
    <div className="visual" ref={box}>
      <button type="button" className={`ghost small visual-btn ${prefs.kinds.length ? "on" : ""}`} onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); setAt({ left: Math.max(8, Math.min(r.left, window.innerWidth - 660)), top: r.bottom + 4 }); setOpen(!open); }} title={t("visual.hint")} aria-expanded={open}>
        👁 {t("visual.title")}{prefs.kinds.length ? ` · ${prefs.kinds.length}` : ""}{prefs.kinds.length ? ` · ${t("visual.found", { n: patterns.length })}` : ""}{loading ? " …" : ""}
      </button>
      {open && (
        <div className="visual-pop" role="dialog" aria-label={t("visual.title")} style={at ? { left: at.left, top: at.top } : undefined}>
          <div className="row visual-head"><b>{t("visual.title")}</b> <span className="muted small" style={{ marginLeft: 10 }}>{t("visual.max", { n: prefs.kinds.length, max: MAX_VISUAL })}</span></div>
          <div className="visual-kinds">
            {VISUAL_KINDS.map((k) => {
              const on = prefs.kinds.includes(k);
              return (
                <div key={k} className={`visual-kind ${on ? "on" : ""}`}>
                  <label className={`check small ${!on && prefs.kinds.length >= MAX_VISUAL ? "muted" : ""}`} title={t(`visual.kind_hint.${k}`)}>
                    <input type="checkbox" name={`visual-${k}`} checked={on} disabled={!on && prefs.kinds.length >= MAX_VISUAL} onChange={() => toggle(k)} />
                    <span className="visual-dot" style={{ background: KIND_COLOR[k] }} /> {t(`visual.kind.${k}`)}
                  </label>
                  {on && (
                    <span className="visual-tf">
                      {VISUAL_TFS.map((tf) => <button key={tf} type="button" name={`visual-tf-${k}-${tf}`} className={`ghost small tf-btn ${tfsOf(prefs, k).includes(tf) ? "on" : ""}`} onClick={() => tfToggle(k, tf)}>{tfLabel(tf)}</button>)}
                      <label className="small" title={t("visual.bars_hint")}>{t("visual.bars")}
                        <input className="visual-bars" name={`visual-bars-${k}`} inputMode="numeric" key={`${k}${barsOf(prefs, k)}`} defaultValue={barsOf(prefs, k)}
                          onBlur={(e) => setBars(k, +e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") setBars(k, +e.currentTarget.value); }} />
                      </label>
                    </span>
                  )}
                </div>
              );
            })}
          </div>
          {errors.length > 0 && <p className="small down">{errors.join(" · ")}</p>}
          {prefs.kinds.length === 0 && <p className="muted small">{t("visual.pick")}</p>}
          {prefs.kinds.length > 0 && list.length === 0 && !loading && <p className="muted small">{t("visual.none")}</p>}
          {list.length > 0 && (
            <table className="tbl small visual-list"><tbody>
              {list.slice(0, 40).map((p, i) => (
                <tr key={i} className={`report-row ${why === i ? "on" : ""} ${p.status === "broken" ? "muted" : ""}`} onClick={() => setWhy(why === i ? null : i)}>
                  <td><span className="visual-dot" style={{ background: KIND_COLOR[p.kind] }} /> {t(`visual.name.${p.name}`)} <span className="muted">{tfLabel(p.tf)}</span>
                    {why === i && <ul className="visual-why">{p.why.map((w, k) => <li key={k}>{whyText(w, t)}</li>)}
                      {p.target !== null && <li>{t("visual.target", { p: p.target })}</li>}{p.stop !== null && <li>{t("visual.stop", { p: p.stop })}</li>}</ul>}</td>
                  <td className="r">{p.bias > 0 ? <span className="up">▲</span> : p.bias < 0 ? <span className="down">▼</span> : "·"}</td>
                  <td className="r">{t(`visual.status.${p.status}`)}</td>
                  <td className="r" title={t("visual.score_hint")}>{p.score}</td>
                  <td className="r mono">{p.dist > 0 ? "+" : ""}{p.dist.toFixed(2)}%</td>
                </tr>
              ))}
            </tbody></table>
          )}
          <p className="muted xs">{t("visual.note")}</p>
        </div>
      )}
    </div>
  );
}
