// «Отчёты» (owner 2026-11-28): a window of its own, opened next to «Анализ рынка». Tabs: «Сделки» — every closed
// trade (strategies, grid, by hand) with all its numbers: the trade itself and the coin's market-analysis numbers at
// open or at close, in the same column groups as the market analysis; sort by clicking any column; filters of any
// number of conditions; delete the trades of a filter (kept in reports\archive) or clear everything. «По стратегиям»
// and «По монетам» — the summaries that used to be in the strategies window.
import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";
import { reportApi, strategyApi, type Report, type ReportTrade } from "./strategies.ts";
import { reasonText } from "./report-logic.ts";
import { isTick } from "./tick-logic.ts";
import { ALL_FILTER_FIELDS, COL_GROUPS, FILTER_FIELDS, hintKey } from "./market-logic.ts";
import { ReportPane, fieldText } from "./ReportPane.tsx";
import { DATE_COLS, TRADE_COLS, dealKey, dealStats, dealValue, passAll, sortDeals, type DealCond, type Names, type Op } from "./deals-logic.ts";

interface Props { onClose: () => void; onOpenPair: (p: string) => void; timeZone: string }
/** One decision of the AI review (reports\\ai-reviews.jsonl). */
interface ReviewRow { at: number; key: string; product: string; strategy: string; mode: string; action: string; chance: number | null; tp: number | null; sl: number | null; why: string; refused: string | null; done: boolean | null }

const GROUPS = ["all", "trade", "market", "flow", "vol", "link", "fut", "book", "pat"] as const;
type Group = typeof GROUPS[number];
/** Columns of a group: the trade's own, or the trade's key columns + the group's analysis fields at open / close. */
function columns(g: Group, when: "in" | "out"): string[] {
  if (g === "trade") return [...TRADE_COLS];
  // owner 2026-11-28: every column of the filter list in one row (scroll sideways), each can be hidden
  if (g === "all") return [...TRADE_COLS, ...ALL_FILTER_FIELDS.map((f) => `in.${f}`), ...ALL_FILTER_FIELDS.map((f) => `out.${f}`)];
  const fields = g === "market" ? [...FILTER_FIELDS] : [...(COL_GROUPS[g] ?? [])];
  return ["no", "closed", "pair", "strategy", "pnl", "pnlp", ...fields.map((f) => `${when}.${f}`)];
}

// hidden columns (owner 2026-11-28: «кнопка скрыть или открыть»), kept in the webview between starts
const HID_KEY = "tickvane.reports.hidden";
const readHidden = (): string[] => { try { const x = JSON.parse(localStorage.getItem(HID_KEY) ?? "[]") as unknown; return Array.isArray(x) ? x.filter((v): v is string => typeof v === "string") : []; } catch { return []; } };
const writeHidden = (x: string[]) => { try { localStorage.setItem(HID_KEY, JSON.stringify(x)); } catch { /* storage unavailable: this run only */ } };

// kept while the app runs (the window is opened and closed often)
let keep: { tab: "deals" | "strategies" | "coins"; group: Group; when: "in" | "out"; sort: { k: string; dir: "asc" | "desc" }; conds: DealCond[] } =
  { tab: "deals", group: "all", when: "in", sort: { k: "closed", dir: "desc" }, conds: [] };

export function ReportsWindow({ onClose, onOpenPair, timeZone }: Props) {
  const { t, locale } = useI18n();
  const [tab, setTab] = useState(keep.tab);
  const [group, setGroup] = useState<Group>(keep.group);
  const [when, setWhen] = useState(keep.when);
  const [sort, setSort] = useState(keep.sort);
  const [conds, setConds] = useState<DealCond[]>(keep.conds);
  useEffect(() => { keep = { tab, group, when, sort, conds }; }, [tab, group, when, sort, conds]);
  const [rep, setRep] = useState<Report | null>(null);
  const [names, setNames] = useState<Names>({});
  // saved filter names by id (the common ones shown short: «рынок растёт», «узкий спред» …)
  const [fltNames, setFltNames] = useState<Record<string, string>>({});
  useEffect(() => {
    invoke<string>("scan_table").then((r) => setFltNames(Object.fromEntries(((JSON.parse(r) as { filters?: { id: string; name: string }[] }).filters ?? [])
      .map((f) => [f.id, f.name.replace(/^ИИ\s+/, "").replace(/^(Общий|Common|Común):\s*/i, "").replace(/\s*\(.*$/, "")])))).catch(() => undefined);
  }, []);
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const [open1, setOpen1] = useState<string | null>(null);
  const [full, setFull] = useState<Record<string, ReportTrade>>({});
  const [sure, setSure] = useState<"" | "del" | "all">("");
  const [page, setPage] = useState(0);
  const [hidden, setHiddenState] = useState<string[]>(readHidden);
  const setHidden = (x: string[]) => { const u = [...new Set(x)]; writeHidden(u); setHiddenState(u); };
  const [showHidden, setShowHidden] = useState(false);
  const allCols = columns(group, when);
  const cols = allCols.filter((k) => !hidden.includes(k));
  const hiddenHere = allCols.filter((k) => hidden.includes(k));
  // the analysis numbers the list needs (its columns and filters); the rest come with one trade when it is opened.
  // Owner 2026-11-28: there can be 100 000+ trades — all are loaded once, then only the new ones every 5 s.
  const need = useMemo(() => [...new Set([...cols, ...conds.map((c) => c.k)].filter((k) => k.includes(".")).map((k) => k.slice(k.indexOf(".") + 1)))].sort(), [cols.join(","), conds]); // eslint-disable-line react-hooks/exhaustive-deps
  const needKey = need.join(",");
  const store = useRef({ next: 0, key: "\u0000", trades: [] as ReportTrade[] });
  const needRef = useRef(need);
  needRef.current = need;
  const load = (again = false) => {
    const s = store.current, want = needRef.current, key = want.join(",");
    const from = again || s.key !== key ? 0 : s.next;
    return reportApi.get(from, want).then((r) => {
      if (needRef.current.join(",") !== key) return;
      s.trades = from === 0 || r.reset ? r.trades : r.trades.length ? s.trades.concat(r.trades) : s.trades;
      s.next = r.next ?? 0; s.key = key;
      setRep({ ...r, trades: s.trades }); setErr("");
    }).catch((e) => setErr(String(e)));
  };
  useEffect(() => { void load(true); }, [needKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    strategyApi.listAll().then((xs) => setNames(Object.fromEntries(xs.map((x) => [x.id, { name: x.name, type: isTick(x) ? x.type : "candle", flt: isTick(x) ? String(x.p.flt_saved ?? "") : "" }])))).catch(() => undefined);
    const id = setInterval(() => void load(), 5000);
    return () => clearInterval(id);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // what the AI review said about this pair while the trade was alive
  const [reviews, setReviews] = useState<Record<string, ReviewRow[]>>({});
  useEffect(() => {
    if (!open1 || reviews[open1]) return;
    const x = (rep?.trades ?? []).find((y) => dealKey(y) === open1);
    if (!x) return;
    invoke<string>("review_log", { product: x.product, from: x.opened - 30 * 60_000, to: x.closed })
      .then((r) => setReviews((m) => ({ ...m, [open1]: (JSON.parse(r) as ReviewRow[]).filter((v) => !x.strategy || v.strategy === x.strategy) })))
      .catch(() => undefined);
  }, [open1]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!open1 || full[open1]) return;
    void reportApi.deal(open1).then((x) => { if (x) setFull((f) => ({ ...f, [open1]: x })); }).catch(() => undefined);
  }, [open1]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => setPage(0), [conds, sort]);

  const all = rep?.trades ?? [];
  const list = useMemo(() => sortDeals(all.filter((x) => passAll(x, conds, names)), sort.k, sort.dir, names, locale), [all, conds, names, sort, locale]);
  const st = useMemo(() => dealStats(list), [list]);
  const PAGE = 500;
  const pages = Math.max(1, Math.ceil(list.length / PAGE));
  const pg = Math.min(page, pages - 1);

  // ── labels and cells ──
  const fieldName = (f: string) => { const k = `scan.f.field.${f}`; const s = t(k); return s === k ? f : s; };
  const colName = (k: string) => k.startsWith("in.") ? `${fieldName(k.slice(3))} · ${t("deals.at_open")}` : k.startsWith("out.") ? `${fieldName(k.slice(4))} · ${t("deals.at_close")}` : t(`deals.col.${k}`);
  const colShort = (k: string) => k.startsWith("in.") || k.startsWith("out.") ? (() => { const f = k.slice(k.indexOf(".") + 1); const s = t(`scan.c.${f}`); return s === `scan.c.${f}` ? f : s; })() : t(`deals.col.${k}`);
  const n = (x: number, d = 2) => x.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });
  const signed = (x: number, d = 2, unit = "") => <span className={x > 0 ? "up" : x < 0 ? "down" : "muted"}>{x > 0 ? "+" : x < 0 ? "−" : ""}{n(Math.abs(x), d)}{unit}</span>;
  const dt = (ms: number) => new Date(ms).toLocaleString(locale, { timeZone, day: "2-digit", month: "2-digit", year: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const dur = (min: number) => min < 1 ? `${Math.round(min * 60)} ${t("deals.sec")}` : min < 60 ? `${Math.round(min)} ${t("deals.min")}` : `${Math.floor(min / 60)} ${t("deals.hour")} ${Math.round(min % 60)} ${t("deals.min")}`;
  const typeText = (v: string) => ["manual", "grid", "strategy"].includes(v) ? t(`deals.type.${v}`) : v === "candle" ? t("tree.type.candle") : t(`tick.type.${v}`);
  const valueText = (k: string, v: number | string | null): string => {
    if (v === null || v === "") return "—";
    if (k === "type") return typeText(String(v));
    if (k === "horizon") return t(`deals.hz.${v}`);
    if (k === "first") return t(`deals.first.${v}`);
    if (k === "flt") return String(v).split(", ").map((f) => fltNames[f] ?? f).join(" + ");
    if (k === "side") return t(`deals.side.${v}`);
    if (k === "exit") return t(`report.exit.${v}`);
    if (k === "why_in") return reasonText(String(v), t);
    return String(v);
  };
  const cell = (x: ReportTrade, k: string) => {
    const v = dealValue(x, k, names);
    const cls = typeof v === "number" ? "r mono" : "";
    if (v === null) return <td key={k} className={`${cls} muted`}>—</td>;
    if (DATE_COLS.has(k)) return <td key={k} className="muted mono small">{dt(v as number)}</td>;
    if (k === "no") return <td key={k} className="mono small deal-no">#{x.id}</td>;
    if (k === "dur") return <td key={k} className="r small">{dur(v as number)}</td>;
    if (k === "mfe_t" || k === "mae_t") return <td key={k} className="r small">{dur((v as number) / 60)}</td>;
    if (k === "pair") return <td key={k}><button type="button" className="linklike pair-link" onClick={(e) => { e.stopPropagation(); onOpenPair(x.product); onClose(); }}>{x.product}</button></td>;
    if (k === "pnl") return <td key={k} className="r mono">{signed(v as number)}</td>;
    if (k === "pnlp" || k === "mfe" || k === "mae") return <td key={k} className="r mono">{signed(v as number, 2, " %")}</td>;
    if (k === "usd") return <td key={k} className="r mono">{n(v as number)}</td>;
    if (k === "entry") return <td key={k} className="r mono">{x.entry}</td>;
    if (k === "exitp") return <td key={k} className="r mono">{x.exit}</td>;
    if (k === "qty") return <td key={k} className="r mono">{x.qty}</td>;
    if (k.startsWith("in.") || k.startsWith("out.")) return <td key={k} className="r mono small">{fieldText(k.slice(k.indexOf(".") + 1), v as number, locale)}</td>;
    return <td key={k} className={`small ${k === "why_in" ? "report-why" : ""}`}>{valueText(k, v)}</td>;
  };
  const head = (k: string) => (
    <th key={k} className={`sortable ${!DATE_COLS.has(k) && (typeof dealValue(all[0] ?? ({} as ReportTrade), k, names) === "number" || k.includes(".")) ? "r" : ""} ${sort.k === k ? "on" : ""}`} title={k.includes(".") ? `${colName(k)} — ${t(hintKey(k.slice(k.indexOf(".") + 1)))}` : t(`deals.h.${k}`)}
      onClick={() => setSort({ k, dir: sort.k === k && sort.dir === "desc" ? "asc" : "desc" })}>{colShort(k)}{k.startsWith("in.") ? <sub>{t("deals.in_short")}</sub> : k.startsWith("out.") ? <sub>{t("deals.out_short")}</sub> : null}{sort.k === k ? (sort.dir === "desc" ? " ▼" : " ▲") : ""}
      <button type="button" className="col-hide" title={t("deals.hide_col")} aria-label={t("deals.hide_col")} onClick={(e) => { e.stopPropagation(); setHidden([...hidden, k]); }}>–</button></th>
  );

  // ── filters ──
  const setCond = (i: number, c: Partial<DealCond>) => setConds(conds.map((x, j) => (j === i ? { ...x, ...c } : x)));
  const placeholder = (k: string) => DATE_COLS.has(k) ? "28.11.2026" : k === "horizon" ? "scalp / intraday / swing" : k === "side" ? "long / short" : k === "exit" ? "tp / sl / time_stop" : k === "pair" ? "BTC" : k === "flt" ? "ai-c-trend / ai-c-up" : k === "strategy" ? t("deals.ph.text") : "0";

  // ── deleting ──
  const del = () => {
    if (sure !== "del") { setSure("del"); setTimeout(() => setSure(""), 5000); return; }
    setSure("");
    reportApi.remove(list.map(dealKey)).then((k) => { setMsg(t("deals.deleted", { n: k })); void load(true); }).catch((e) => setMsg(String(e)));
  };
  const clearAll = () => {
    if (sure !== "all") { setSure("all"); setTimeout(() => setSure(""), 5000); return; }
    setSure("");
    reportApi.clear().then((f) => { setMsg(t("report.cleared", { file: f })); void load(true); }).catch((e) => setMsg(String(e)));
  };

  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal reports-window" role="dialog" aria-modal="true" aria-label={t("deals.title")}>
        <div className="modal-head">
          <h2>{t("deals.title")}</h2>
          <span className="seg" role="tablist">
            {(["deals", "strategies", "coins"] as const).map((x) => <button key={x} type="button" role="tab" aria-selected={tab === x} className={`ghost small reports-tab-${x} ${tab === x ? "on" : ""}`} onClick={() => setTab(x)}>{t(`deals.tab.${x}`)}</button>)}
          </span>
          {tab === "deals" && <>
            <label className="small muted">{t("scan.cols")}
              <select name="deals-cols" value={group} onChange={(e) => setGroup(e.target.value as Group)}>
                {GROUPS.map((g) => <option key={g} value={g}>{g === "all" ? t("deals.cols.all") : g === "trade" ? t("deals.cols.trade") : g === "market" ? t("deals.cols.market") : t(`scan.cols.${g}`)}</option>)}
              </select>
            </label>
            {group !== "trade" && group !== "all" && <label className="small muted">{t("deals.when")}
              <select name="deals-when" value={when} onChange={(e) => setWhen(e.target.value as "in" | "out")}>
                <option value="in">{t("deals.at_open")}</option><option value="out">{t("deals.at_close")}</option>
              </select>
            </label>}
            <button type="button" className="ghost small deals-add-cond" onClick={() => setConds([...conds, { k: "pnl", op: ">", v: "" }])}>＋ {t("deals.add_cond")}</button>
            <button type="button" className="ghost small report-folder" title={rep?.file ?? ""} onClick={() => void reportApi.openFolder().catch((e) => setMsg(String(e)))}>📂 {t("report.folder")}</button>
          </>}
          <span className="spacer" />
          <button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button>
        </div>
        {tab !== "deals" && <div className="reports-body"><ReportPane names={names} timeZone={timeZone} view={tab} rep={rep} onReload={() => void load(true)} /></div>}
        {tab === "deals" && <div className="reports-body">
          {conds.length > 0 && (
            <div className="deals-conds">
              {conds.map((c, i) => (
                <div className="row deals-cond" key={i}>
                  <select aria-label={t("scan.f.field")} value={c.k} onChange={(e) => setCond(i, { k: e.target.value, v: "" })}>
                    <optgroup label={t("deals.cols.trade")}>{TRADE_COLS.map((k) => <option key={k} value={k}>{t(`deals.col.${k}`)}</option>)}</optgroup>
                    <optgroup label={t("deals.at_open")}>{ALL_FILTER_FIELDS.map((f) => <option key={f} value={`in.${f}`}>{colName(`in.${f}`)}</option>)}</optgroup>
                    <optgroup label={t("deals.at_close")}>{ALL_FILTER_FIELDS.map((f) => <option key={f} value={`out.${f}`}>{colName(`out.${f}`)}</option>)}</optgroup>
                  </select>
                  <select aria-label={t("scan.f.op")} value={c.op} onChange={(e) => setCond(i, { op: e.target.value as Op })}>
                    {(["<", ">", "=", "!=", "has"] as const).map((o) => <option key={o} value={o}>{t(`deals.op.${o === "!=" ? "ne" : o === ">" ? "gt" : o === "<" ? "lt" : o === "=" ? "eq" : "has"}${DATE_COLS.has(c.k) ? "_d" : ""}`)}</option>)}
                  </select>
                  <input className="deals-cond-v" name={`deals-cond-${i}`} value={c.v} placeholder={placeholder(c.k)} onChange={(e) => setCond(i, { v: e.target.value })} />
                  <button type="button" className="ghost small" onClick={() => setConds(conds.filter((_, j) => j !== i))} aria-label={t("deals.remove_cond")}>✕</button>
                </div>
              ))}
              <div className="row">
                <button type="button" className="ghost small" onClick={() => setConds([])}>{t("deals.reset")}</button>
                <span className="muted small">{t("deals.cond_hint")}</span>
              </div>
            </div>
          )}
          {hiddenHere.length > 0 && (
            <div className="deals-hidden small">
              <button type="button" className="ghost small deals-hidden-toggle" onClick={() => setShowHidden(!showHidden)}>{showHidden ? "▾" : "▸"} {t("deals.hidden", { n: hiddenHere.length })}</button>
              <button type="button" className="ghost small" onClick={() => setHidden(hidden.filter((k) => !allCols.includes(k)))}>{t("deals.show_all")}</button>
              {showHidden && hiddenHere.map((k) => <button key={k} type="button" className="ghost small col-show" title={t("deals.show_col")} onClick={() => setHidden(hidden.filter((x) => x !== k))}>＋ {colName(k)}</button>)}
            </div>
          )}
          {group === "all" && (
            <div className="row deals-quick small">
              <span className="muted">{t("deals.quick")}</span>
              <button type="button" className="ghost small" onClick={() => setHidden([...hidden, ...allCols.filter((k) => k.startsWith("in."))])}>{t("deals.hide_in")}</button>
              <button type="button" className="ghost small" onClick={() => setHidden([...hidden, ...allCols.filter((k) => k.startsWith("out."))])}>{t("deals.hide_out")}</button>
              <button type="button" className="ghost small" onClick={() => setHidden([...hidden, ...allCols.filter((k) => k.includes(".") && !list.some((x) => dealValue(x, k, names) !== null))])}>{t("deals.hide_empty")}</button>
            </div>
          )}
          <div className="row wrap deals-stats small">
            <span>{t("deals.shown", { n: list.length, all: all.length })}</span>
            <span>{t("report.col.win")}: <b>{st.n ? `${n(st.winRate, 0)} %` : "—"}</b></span>
            <span>{t("report.col.net")}: <b>{signed(st.net)}</b></span>
            <span>{t("report.col.avg")}: {st.n ? signed(st.avg) : "—"}</span>
            <span>{t("report.col.best")}: {st.n ? signed(st.best) : "—"}</span>
            <span>{t("report.col.worst")}: {st.n ? signed(st.worst) : "—"}</span>
            <span>PF: {st.pf === null ? "—" : n(st.pf)}</span>
            <span className="spacer" />
            <button type="button" className={`ghost small deals-delete ${sure === "del" ? "danger" : ""}`} disabled={list.length === 0} title={t("deals.delete_hint")} onClick={del}>
              🗑 {sure === "del" ? t("deals.delete_sure", { n: list.length }) : conds.length ? t("deals.delete", { n: list.length }) : t("deals.delete_all_shown", { n: list.length })}</button>
            <button type="button" className={`ghost small report-clear ${sure === "all" ? "danger" : ""}`} title={t("report.clear_hint")} onClick={clearAll}>{sure === "all" ? t("report.clear_sure") : t("report.clear")}</button>
          </div>
          {msg && <p className="small">{msg}</p>}
          {err && <p className="small down">{t("report.error")}</p>}
          {all.length === 0 && !err && <p className="muted">{t("report.none")}</p>}
          {all.length > 0 && (
            <div className="deals-wrap">
              <table className="tbl deals-table">
                <thead><tr>{cols.map(head)}</tr></thead>
                <tbody>{list.slice(pg * PAGE, (pg + 1) * PAGE).map((x) => {
                  const k = dealKey(x);
                  return (
                    <Fragment key={k}>
                      <tr className={`report-row ${open1 === k ? "on" : ""}`} onClick={() => setOpen1(open1 === k ? null : k)} title={t("report.click_details")}>{cols.map((c) => cell(x, c))}</tr>
                      {open1 === k && <tr className="report-snap-row"><td colSpan={cols.length}>{details(x)}</td></tr>}
                    </Fragment>
                  );
                })}</tbody>
              </table>
              {pages > 1 && <div className="row deals-pager small">
                <button type="button" className="ghost small" disabled={pg === 0} onClick={() => setPage(0)}>«</button>
                <button type="button" className="ghost small" disabled={pg === 0} onClick={() => setPage(pg - 1)}>‹</button>
                <span>{t("deals.page", { p: pg + 1, of: pages, from: pg * PAGE + 1, to: Math.min(list.length, (pg + 1) * PAGE), n: list.length })}</span>
                <button type="button" className="ghost small" disabled={pg >= pages - 1} onClick={() => setPage(pg + 1)}>›</button>
                <button type="button" className="ghost small" disabled={pg >= pages - 1} onClick={() => setPage(pages - 1)}>»</button>
              </div>}
            </div>
          )}
        </div>}
      </div>
    </div>
  );

  /** Everything about one trade: its own fields, and every analysis number at open and at close. */
  function details(x0: ReportTrade) {
    const x = full[dealKey(x0)] ?? x0;
    const fields = ALL_FILTER_FIELDS.filter((f) => x.in?.[f] !== undefined || x.out?.[f] !== undefined);
    return (
      <div className="deals-detail">
        <table className="tbl small"><tbody>{TRADE_COLS.map((k) => <tr key={k}><td className="muted">{t(`deals.col.${k}`)}</td>{cell(x, k)}</tr>)}</tbody></table>
        {(reviews[dealKey(x0)] ?? []).length > 0 && (
          <table className="tbl small deals-reviews"><thead><tr><th>{t("ai.review.title")}</th><th>{t("ai.review.col.action")}</th><th className="r">{t("ai.review.col.chance")}</th><th>{t("ai.review.col.why")}</th><th>{t("ai.review.col.result")}</th></tr></thead>
            <tbody>{(reviews[dealKey(x0)] ?? []).filter((v) => v.action !== "keep" || v.chance !== null).slice(-30).map((v, i) => (
              <tr key={i}><td className="muted mono">{new Date(v.at).toLocaleTimeString(locale, { timeZone, hour: "2-digit", minute: "2-digit" })} {v.key}</td>
                <td>{t(`ai.review.act.${v.action}`)}{v.tp !== null ? ` TP ${v.tp}` : ""}{v.sl !== null ? ` SL ${v.sl}` : ""}</td>
                <td className="r mono">{v.chance === null ? "—" : `${Math.round(v.chance)} %`}</td><td className="report-why">{v.why}</td>
                <td className="small">{v.refused ? `${t("ai.review.refused")}: ${t(`ai.review.why.${v.refused}`)}` : v.mode === "advise" ? t("ai.review.advised") : v.done ? t("ai.review.done") : v.action === "keep" ? "" : t("ai.review.failed")}</td></tr>
            ))}</tbody></table>
        )}
        {fields.length === 0 ? <p className="muted small">{t("report.no_snap")}</p> : (
          <table className="tbl report-snap small mono"><thead><tr><th>{t("report.col.field")}</th><th className="r">{t("report.col.at_open")}</th><th className="r">{t("report.col.at_close")}</th></tr></thead>
            <tbody>{fields.map((f) => <tr key={f} title={t(hintKey(f))}><td>{fieldName(f)} <span className="muted">{f}</span></td><td className="r">{fieldText(f, x.in?.[f], locale)}</td><td className="r">{fieldText(f, x.out?.[f], locale)}</td></tr>)}</tbody></table>
        )}
      </div>
    );
  }
}
