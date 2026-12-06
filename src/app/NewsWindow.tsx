// «Новости» (owner 2026-12-05): the economic calendar that moves the market, next to «Отчёты» in both venues' windows,
// with the AI's estimate in percent — long (crypto up) or short (down) — made before the release (src-tauri/src/news.rs).
import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";

interface Props { onClose: () => void; timeZone: string }
interface Est { long: number; short: number; why: string; at: number }
export interface NewsEvent { id: string; title: string; country: string; at: number; impact: string; forecast: string; previous: string; est: Est | null }
interface NewsList { fetched: number; error: string; busy: string[]; events: NewsEvent[] }

type Level = "high" | "medium" | "all";
let keep: { level: Level; usd: boolean } = { level: "medium", usd: true };

/** Events that pass the window's filters: impact level and «USD only». */
export function newsPass(e: NewsEvent, level: Level, usd: boolean): boolean {
  const imp = e.impact.toLowerCase();
  if (usd && e.country !== "USD") return false;
  if (level === "high") return imp === "high";
  if (level === "medium") return imp === "high" || imp === "medium";
  return true;
}

/** «через 2 ч 05 мин» / «прошло» as hours and minutes until the event. */
function until(ms: number): [number, number] { const m = Math.max(0, Math.round(ms / 60_000)); return [Math.floor(m / 60), m % 60]; }

export function NewsWindow({ onClose, timeZone }: Props) {
  const { t, locale } = useI18n();
  const [list, setList] = useState<NewsList | null>(null);
  const [err, setErr] = useState("");
  const [level, setLevel] = useState<Level>(keep.level);
  const [usd, setUsd] = useState(keep.usd);
  const [open1, setOpen1] = useState<string | null>(null);
  const [asking, setAsking] = useState<string[]>([]);
  const [now, setNow] = useState(Date.now());
  useEffect(() => { keep = { level, usd }; }, [level, usd]);
  const load = (force = false) => invoke<string>("news_list", { force }).then((r) => { setList(JSON.parse(r) as NewsList); setErr(""); }).catch((e) => setErr(String(e)));
  useEffect(() => {
    void load();
    const id = setInterval(() => { setNow(Date.now()); void load(); }, 60_000);
    return () => clearInterval(id);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const ask = (id: string) => {
    setAsking((a) => [...a, id]);
    invoke<string>("news_estimate", { id }).then(() => load()).catch((e) => setErr(String(e))).finally(() => setAsking((a) => a.filter((x) => x !== id)));
  };
  const dayFmt = useMemo(() => new Intl.DateTimeFormat(locale, { timeZone, weekday: "long", day: "numeric", month: "long" }), [locale, timeZone]);
  const timeFmt = useMemo(() => new Intl.DateTimeFormat(locale, { timeZone, hour: "2-digit", minute: "2-digit" }), [locale, timeZone]);
  const rows = (list?.events ?? []).filter((e) => newsPass(e, level, usd));
  // grouped by day in the chosen time zone
  const days: [string, NewsEvent[]][] = [];
  for (const e of rows) {
    const d = dayFmt.format(e.at);
    const last = days[days.length - 1];
    if (last && last[0] === d) last[1].push(e); else days.push([d, [e]]);
  }
  const next = rows.find((e) => e.at > now);
  const errText = (s: string) => /no_key|not set up/.test(s) ? t("news.err.no_ai") : /news_bad_answer/.test(s) ? t("news.err.bad_answer") : s;
  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal news-window" role="dialog" aria-modal="true" aria-label={t("news.title")}>
        <div className="modal-head">
          <h2>{t("news.title")}</h2>
          <label className="small muted">{t("news.level")}
            <select name="news-level" value={level} onChange={(e) => setLevel(e.target.value as Level)}>
              <option value="high">{t("news.level.high")}</option>
              <option value="medium">{t("news.level.medium")}</option>
              <option value="all">{t("news.level.all")}</option>
            </select>
          </label>
          <label className="small"><input type="checkbox" checked={usd} onChange={(e) => setUsd(e.target.checked)} /> {t("news.usd_only")}</label>
          <button type="button" className="ghost small" onClick={() => void load(true)} title={t("news.refresh_hint")}>⟳ {t("news.refresh")}</button>
          <span className="spacer" />
          <button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button>
        </div>
        <p className="muted small news-help">{t("news.help")}</p>
        {next && <p className="small news-next">{t("news.next", { title: `${next.country} ${next.title}`, h: until(next.at - now)[0], m: String(until(next.at - now)[1]).padStart(2, "0") })}</p>}
        {list?.error && <p className="error small">{t("news.err.feed", { error: list.error })}</p>}
        {err && <p className="error small">{errText(err)}</p>}
        {!list && !err && <p className="muted">{t("news.loading")}</p>}
        {list && rows.length === 0 && <p className="muted">{t("news.empty")}</p>}
        <div className="news-list">
          {days.map(([d, evs]) => (
            <section key={d}>
              <h3 className="news-day">{d}</h3>
              <table className="news-table">
                <thead><tr>
                  <th>{t("news.col.time")}</th><th>{t("news.col.cur")}</th><th>{t("news.col.event")}</th><th>{t("news.col.forecast")}</th><th>{t("news.col.previous")}</th><th>{t("news.col.ai")}</th>
                </tr></thead>
                <tbody>
                  {evs.map((e) => {
                    const past = e.at <= now;
                    const busy = asking.includes(e.id) || (list?.busy ?? []).includes(e.id);
                    const imp = e.impact.toLowerCase();
                    return (
                      <tr key={e.id} className={`news-row imp-${imp} ${past ? "past" : ""}`}>
                        <td className="mono">{timeFmt.format(e.at)}{!past && e.at - now < 24 * 3_600_000 && <div className="muted small">{t("news.in", { h: until(e.at - now)[0], m: String(until(e.at - now)[1]).padStart(2, "0") })}</div>}</td>
                        <td><span className={`news-imp imp-${imp}`} title={t(`news.imp.${imp === "high" || imp === "medium" ? imp : "low"}`)}>●</span> {e.country}</td>
                        <td>{e.title}</td>
                        <td className="mono">{e.forecast || "—"}</td>
                        <td className="mono">{e.previous || "—"}</td>
                        <td className="news-ai">
                          {e.est ? (
                            <button type="button" className="ghost news-est" onClick={() => setOpen1(open1 === e.id ? null : e.id)} title={e.est.why}>
                              <span className="news-bar" aria-hidden="true"><span className="up" style={{ width: `${e.est.long}%` }} /><span className="down" style={{ width: `${e.est.short}%` }} /></span>
                              <span className="ok">{t("news.long", { p: e.est.long })}</span> / <span className="bad">{t("news.short", { p: e.est.short })}</span>
                            </button>
                          ) : null}
                          {!past && <button type="button" className="ghost small" disabled={busy} onClick={() => ask(e.id)}>{busy ? t("news.asking") : e.est ? t("news.again") : t("news.ask")}</button>}
                          {open1 === e.id && e.est && <div className="small news-why">{e.est.why}<div className="muted">{t("news.made", { time: timeFmt.format(e.est.at) })}</div></div>}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </section>
          ))}
        </div>
        <p className="muted small">{t("news.source")}</p>
      </div>
    </div>
  );
}
