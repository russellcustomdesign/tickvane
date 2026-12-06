// «Анализ рынка»: every spot pair of one quote currency with volumes (24 h, 4 h, 5 min, 1 min), the largest buy /
// sell trade (1 min, 15 min, 1 h, 4 h) and the trend of the last 20 candles per timeframe as "short | −49°".
// Live: candles are built from every trade; the window reads the table every second. Click a pair to open it.
import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";
import { ALL_FILTER_FIELDS, COL_GROUPS, compact, EXT_FIELDS, extText, hintKey, isFutView, marketFor, newFilterId, parseAmount, passRows, sortRows, trendLabel, type ScanFilter, type ScanMarket, type ScanRow, type ScanTable, type ScanSort } from "./market-logic.ts";

interface Props { venue?: string; onClose: () => void; onOpenPair: (p: string) => void; timeZone: string }

let lastQuote: ScanMarket = "USD";
let lastSort: ScanSort = { key: "vol24", dir: "desc" };
let lastFilter = "";
let lastCols = "base";

const TF = ["1m", "5m", "15m", "1h", "4h", "1d"] as const;
const MAXW = ["1m", "15m", "1h", "4h"] as const;

export function MarketAnalysis({ venue = "coinbase", onClose, onOpenPair, timeZone }: Props) {
  const { t, locale } = useI18n();
  // owner 2026-12-05: only USD pairs (no USDC tab on any exchange)
  const [quote, setQuoteState] = useState<ScanMarket>(lastQuote === "USDC" ? "USD" : venue === "kraken" && lastQuote === "FUT" ? "PERP" : venue !== "kraken" && (lastQuote === "PERP" || lastQuote === "KFUT" || lastQuote === "MARGIN") ? "USD" : lastQuote);
  // Kraken has no common «FUT» view: a futures filter opens «Перпы»
  const mf = (f: ScanFilter, q: ScanMarket): ScanMarket => { const m = marketFor(f, q); return venue === "kraken" && m === "FUT" ? "PERP" : m; };
  const [data, setData] = useState<ScanTable | null>(null);
  const [err, setErr] = useState("");
  const [name, setName] = useState("");
  const [minVol, setMinVol] = useState("");
  const [sort, setSortState] = useState(lastSort);
  const setSort = (s: ScanSort) => { lastSort = s; setSortState(s); };
  // filters: the chosen one narrows the table; the editor changes a copy until «Сохранить»
  const [fid, setFidState] = useState(lastFilter);
  const setFid = (x: string) => {
    lastFilter = x; setFidState(x);
    // a filter shows the table of its market
    const f = (data?.filters ?? []).find((y) => y.id === x);
    if (f) setQuoteState(mf(f, quote));
  };
  const [draft, setDraft] = useState<ScanFilter | null>(null);
  // which column group is shown after price / change / 24 h volume: the original columns or a group of new metrics
  const [cols, setColsState] = useState(lastCols);
  const setCols = (c: string) => { lastCols = c; setColsState(c); };
  const extCols = cols === "base" ? [] : [...(COL_GROUPS[cols] ?? [])];
  const [vals, setVals] = useState<string[]>([]);
  const filters = data?.filters ?? [];
  const chosen = filters.find((f) => f.id === fid) ?? null;
  const saveAll = (list: ScanFilter[]) => invoke<string>("scan_filters_save", { json: JSON.stringify(list) }).then((r) => setData(parse(r))).catch((e) => setErr(String(e)));
  const edit = (f: ScanFilter) => { setDraft(JSON.parse(JSON.stringify(f)) as ScanFilter); setVals(f.conds.map((c) => String(c.v))); };
  const startNew = () => edit({ id: newFilterId(filters.map((f) => f.id)), name: t("scan.f.new_name", { n: filters.length + 1 }), alerts: false, market: isFutView(quote) ? "futures" : "spot", conds: [{ f: "vol24", op: ">", v: 1_000_000 }] });
  const saveDraft = () => {
    if (!draft) return;
    const conds = draft.conds.map((c, i) => ({ ...c, v: parseAmount(vals[i] ?? "") })).filter((c) => Number.isFinite(c.v));
    const f = { ...draft, name: draft.name.trim() || draft.id, conds };
    const list = filters.some((x) => x.id === f.id) ? filters.map((x) => (x.id === f.id ? f : x)) : [...filters, f];
    void saveAll(list).then(() => { setFid(f.id); setQuoteState(mf(f, quote)); setDraft(null); });
  };
  const removeDraft = () => { if (!draft) return; void saveAll(filters.filter((x) => x.id !== draft.id)).then(() => { if (fid === draft.id) setFid(""); setDraft(null); }); };
  const parse = (r: string) => JSON.parse(r) as ScanTable;
  useEffect(() => {
    lastQuote = quote;
    invoke<string>("scan_open", { quote }).then((r) => setData(parse(r))).catch((e) => setErr(String(e)));
    const id = setInterval(() => { invoke<string>("scan_table").then((r) => setData(parse(r))).catch(() => undefined); }, 1000);
    return () => clearInterval(id);
  }, [quote]);
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  const refresh = () => { invoke<string>("scan_refresh").then((r) => setData(parse(r))).catch((e) => setErr(String(e))); };
  const rows = useMemo(() => {
    const min = +minVol.replace(",", ".") * 1_000_000 || 0;
    const q = name.trim().toUpperCase();
    return sortRows(passRows(data?.rows ?? [], chosen ? fid : "", data?.pass).filter((r) => (!q || r.id.includes(q)) && r.vol24 >= min), sort);
  }, [data, name, minVol, sort, fid, chosen]);
  const n = (x: number) => compact(x, locale);
  const tm = (ms: number) => (ms ? new Date(ms).toLocaleTimeString(locale, { timeZone }) : "—");
  const head = (key: string, label: string, title?: string) => (
    <th key={key} className={`r sortable ${sort.key === key ? "on" : ""}`} title={title} onClick={() => setSort({ key, dir: sort.key === key && sort.dir === "desc" ? "asc" : "desc" })}>
      {label}{sort.key === key ? (sort.dir === "desc" ? " ▼" : " ▲") : ""}
    </th>
  );
  const maxCell = (r: ScanRow, i: number) => {
    const [b, s] = r.max[i];
    if (!b && !s) return <td key={`m${i}`} className="r muted">—</td>;
    return <td key={`m${i}`} className="r mono small"><span className="up">{n(b)}</span><span className="muted"> / </span><span className="down">{n(s)}</span></td>;
  };
  const trendCell = (r: ScanRow, i: number) => {
    const x = r.trends[i];
    if (!x) return <td key={`t${i}`} className="r muted">—</td>;
    return <td key={`t${i}`} className={`r mono small ${x.d > 0 ? "up" : x.d < 0 ? "down" : "muted"}`} title={t("scan.trend_hint", { chg: x.c.toFixed(2), w: x.w.toFixed(2) })}>{trendLabel(x, t)}</td>;
  };
  // «Паттерны» (owner 2026-11-28): nearest strong support ▼ and resistance ▲ (distance %, score), figure and breakout
  const xv = (r: ScanRow, f: string) => r.x?.[(EXT_FIELDS as readonly string[]).indexOf(f)] ?? null;
  const patCell = (r: ScanRow) => {
    const sup = xv(r, "zsup"), res = xv(r, "zres"), fig = xv(r, "pfig"), brk = xv(r, "pbrk");
    if (sup == null && res == null && fig == null) return <td key="pat" className="r mono small muted scan-pat">—</td>;
    const parts: string[] = [];
    if (sup != null) parts.push(`▼${sup.toLocaleString(locale, { maximumFractionDigits: 1 })}% (${Math.round(xv(r, "zsups") ?? 0)})`);
    if (res != null) parts.push(`▲${res.toLocaleString(locale, { maximumFractionDigits: 1 })}% (${Math.round(xv(r, "zress") ?? 0)})`);
    if (brk) parts.push(`${t("scan.c.pbrk")} ${brk > 0 ? "+" : ""}${Math.round(brk)}`);
    else if (fig) parts.push(`${t("scan.c.pfig")} ${fig > 0 ? "+" : ""}${Math.round(fig)}`);
    const bias = brk || fig || 0;
    return <td key="pat" className={`small mono scan-pat ${bias > 0 ? "up" : bias < 0 ? "down" : ""}`} title={t("scan.h.pat")}>{parts.join(" · ")}</td>;
  };

  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal market-analysis" role="dialog" aria-modal="true" aria-label={t("scan.title")}>
        <div className="modal-head">
          <h2>{t("scan.title")}</h2>
          <span className="quote-filter" role="group">
            {venue === "kraken" ? <>
              {/* Kraken (owner 2026-11-30): spot, margin, perpetuals, futures; the margin pairs load first */}
              {(["USD", "MARGIN"] as const).map((q) => <button key={q} type="button" className={`ghost small q-${q} ${quote === q ? "on" : ""}`} title={q === "MARGIN" ? t("scan.margin_hint") : undefined} onClick={() => { if (chosen && mf(chosen, q) !== q) setFid(""); setQuoteState(q); }}>{q === "MARGIN" ? t("scan.m.margin") : t("scan.m.spot")}</button>)}
              {(["PERP", "KFUT"] as const).map((q) => <button key={q} type="button" className={`ghost small q-${q} ${quote === q ? "on" : ""}`} title={t(q === "PERP" ? "scan.perp_hint" : "scan.kfut_hint")} onClick={() => { if (chosen && mf(chosen, q) !== q) setFid(""); setQuoteState(q); }}>{q === "PERP" ? t("scan.m.perps") : t("scan.m.futures")}</button>)}
            </> : (["USD", "FUT"] as const).map((q) => <button key={q} type="button" className={`ghost small q-${q} ${quote === q ? "on" : ""}`} title={q === "FUT" ? t("scan.fut_hint") : undefined} onClick={() => { if (chosen && mf(chosen, q) !== q) setFid(""); setQuoteState(q); }}>{q === "FUT" ? t("scan.m.futures") : `${t("scan.m.spot")} ${q}`}</button>)}
          </span>
          <input className="scan-name" name="scan-name" placeholder={t("scan.filter")} value={name} onChange={(e) => setName(e.target.value)} />
          <label className="small muted">{t("scan.min_vol")}<input className="scan-vol" name="scan-vol" inputMode="decimal" value={minVol} placeholder="0" onChange={(e) => setMinVol(e.target.value)} /></label>
          <label className="small muted scan-filter-pick">{t("scan.f.label")}
            <select name="scan-filter" value={chosen ? fid : ""} onChange={(e) => { if (e.target.value === "+") startNew(); else setFid(e.target.value); }}>
              <option value="">{t("scan.f.all")}</option>
              {filters.map((f) => <option key={f.id} value={f.id}>{f.alerts ? "🔔 " : ""}{f.market === "futures" ? "[F] " : ""}{f.name} ({data?.pass?.[f.id]?.length ?? 0})</option>)}
              <option value="+">＋ {t("scan.f.new")}</option>
            </select>
          </label>
          {chosen && <button type="button" className="ghost small scan-filter-edit" onClick={() => edit(chosen)}>✎ {t("scan.f.edit")}</button>}
          <label className="small muted">{t("scan.cols")}
            <select name="scan-cols" value={cols} onChange={(e) => setCols(e.target.value)}>
              {["base", "flow", "vol", "link", "fut", "book", "pat"].map((g) => <option key={g} value={g}>{t(`scan.cols.${g}`)}</option>)}
            </select>
          </label>
          <button type="button" className="primary small scan-refresh" onClick={refresh}>↻ {t("scan.refresh")}</button>
          <span className="spacer" />
          <button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button>
        </div>
        <p className="small muted scan-status">
          {err ? <span className="down">{err}</span> : data ? <>
            <span className={data.live ? "up" : "down"}>● {t(data.live ? "scan.live_on" : "scan.live_off")}</span> · {t("scan.status", { done: data.done, total: data.total, at: tm(data.now) })}
          </> : t("search.loading")}
          {data && data.rows.length > 0 && <> · {t("scan.max_since", { min: Math.max(0, ...data.rows.map((r) => r.span)) })}</>}
          {data?.breadth != null && <> · <span className={data.breadth >= 50 ? "up" : "down"} title={t("scan.breadth_hint")}>{t("scan.breadth", { pct: Math.round(data.breadth) })}</span></>}
          {data?.error && <span className="down"> · {data.error}</span>}
        </p>
        {draft && (
          <div className="scan-filter-editor">
            <div className="row">
              <label className="small">{t("scan.f.name")} <input name="scan-filter-name" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} /></label>
              <label className="small">{t("scan.market")}
                <select name="scan-filter-market" value={draft.market ?? "spot"} onChange={(e) => setDraft({ ...draft, market: e.target.value as "spot" | "futures" })}>
                  <option value="spot">{t("scan.m.spot")}</option><option value="futures">{t("scan.m.futures")}</option>
                </select>
              </label>
              <label className="check small"><input type="checkbox" checked={draft.alerts} onChange={(e) => setDraft({ ...draft, alerts: e.target.checked })} /> {t("scan.f.alerts")}</label>
            </div>
            {draft.conds.map((c, i) => (
              <div className="row scan-cond" key={i}>
                <select aria-label={t("scan.f.field")} value={c.f} onChange={(e) => setDraft({ ...draft, conds: draft.conds.map((x, k) => (k === i ? { ...x, f: e.target.value } : x)) })}>
                  {ALL_FILTER_FIELDS.map((f) => <option key={f} value={f}>{t(`scan.f.field.${f}`)}</option>)}
                </select>
                <select aria-label={t("scan.f.op")} value={c.op} onChange={(e) => setDraft({ ...draft, conds: draft.conds.map((x, k) => (k === i ? { ...x, op: e.target.value as ">" | "<" } : x)) })}>
                  <option value=">">{t("scan.f.gt")}</option><option value="<">{t("scan.f.lt")}</option>
                </select>
                <input className={`scan-cond-v ${Number.isFinite(parseAmount(vals[i] ?? "")) ? "" : "bad"}`} inputMode="decimal" value={vals[i] ?? ""} placeholder={c.f.startsWith("tr") ? "30" : "1m"}
                  onChange={(e) => setVals(vals.map((v, k) => (k === i ? e.target.value : v)))} />
                <span className="muted small scan-cond-hint" title={t(hintKey(c.f))}>ⓘ {t(hintKey(c.f)).slice(0, 110)}{t(hintKey(c.f)).length > 110 ? "…" : ""}</span>
                <button type="button" className="ghost small" aria-label={t("scan.f.remove")} onClick={() => { setDraft({ ...draft, conds: draft.conds.filter((_, k) => k !== i) }); setVals(vals.filter((_, k) => k !== i)); }}>×</button>
              </div>
            ))}
            <div className="row">
              <button type="button" className="ghost small scan-cond-add" disabled={draft.conds.length >= 20} onClick={() => { setDraft({ ...draft, conds: [...draft.conds, { f: "tr1h", op: ">", v: 10 }] }); setVals([...vals, "10"]); }}>＋ {t("scan.f.add")}</button>
              <span className="muted small">{t("scan.f.hint")}</span>
              <span className="spacer" />
              {filters.some((x) => x.id === draft.id) && <button type="button" className="ghost small bad" onClick={removeDraft}>{t("scan.f.delete")}</button>}
              <button type="button" className="ghost small" onClick={() => setDraft(null)}>{t("scan.f.cancel")}</button>
              <button type="button" className="primary small scan-filter-save" onClick={saveDraft}>{t("scan.f.save")}</button>
            </div>
          </div>
        )}
        <div className="scan-wrap">
          <table className="tbl scan-table">
            <thead>
              <tr>
                <th className="sortable" onClick={() => setSort({ key: "id", dir: sort.key === "id" && sort.dir === "asc" ? "desc" : "asc" })}>{t("scan.col.pair")}</th>
                {head("price", t("scan.col.price"), t("scan.h.price"))}{head("chg", "24h %", t("scan.h.chg24"))}
                {head("vol24", "24H vol", t("scan.h.vol24"))}
                {cols === "base" && head("zsup", t("scan.col.pat"), t("scan.h.pat"))}
                {isFutView(quote) && cols === "base" && head("cv", t("scan.c.cv"), t("scan.h.cv"))}
                {cols === "base" && <>{head("vol4h", "4H vol", t("scan.h.vol24"))}{head("vol5m", "5m vol", t("scan.h.vol5m"))}{head("vol1m", "1m vol", t("scan.h.vol5m"))}
                {MAXW.map((w, i) => head(`max${i}`, `${w} max`, t("scan.max_hint")))}
                {TF.map((w, i) => head(`trend${i}`, `trend ${w === "1d" ? "24h" : w}`, t("scan.trend_col_hint")))}</>}
                {extCols.map((f) => head(f, t(`scan.c.${f}`), t(`scan.h.${f}`)))}
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.id}>
                  <td><button type="button" className="linklike pair-link" onClick={() => { onOpenPair(r.id); onClose(); }}>{r.id}</button>{r.lev ? <span className="muted small scan-lev" title={t("scan.lev_hint")}> {r.lev}x</span> : null}</td>
                  <td className="r mono">{r.price.toLocaleString(locale, { maximumSignificantDigits: 6 })}</td>
                  <td className={`r mono ${r.chg > 0 ? "up" : r.chg < 0 ? "down" : ""}`}>{r.chg.toFixed(2)}%</td>
                  <td className="r mono">{n(r.vol24)}</td>
                  {cols === "base" && patCell(r)}
                  {isFutView(quote) && cols === "base" && <td className="r mono scan-cv" title={t("scan.h.cv")}>{r.cv ? `${r.cv >= 100 ? Math.round(r.cv).toLocaleString(locale) : r.cv.toLocaleString(locale, { maximumFractionDigits: 2 })} $` : "—"}</td>}
                  {cols === "base" && <><td className="r mono">{n(r.vol4h)}</td><td className="r mono">{n(r.vol5m)}</td><td className="r mono">{n(r.vol1m)}</td>
                  {MAXW.map((_, i) => maxCell(r, i))}
                  {TF.map((_, i) => trendCell(r, i))}</>}
                  {extCols.map((f) => { const v = r.x?.[(EXT_FIELDS as readonly string[]).indexOf(f)]; return <td key={f} className={`r mono small ext-${f} ${v == null ? "muted" : (f.startsWith("dlt") || f === "abs5m" || f.startsWith("chg") || f === "rs1h" || f === "oi1h") ? (v > 0 ? "up" : v < 0 ? "down" : "") : ""}`}>{extText(f, v, locale)}</td>; })}
                </tr>
              ))}
            </tbody>
          </table>
          {data && rows.length === 0 && <p className="muted pad">{data.total ? t("scan.none_match") : t("scan.loading_first")}</p>}
        </div>
      </div>
    </div>
  );
}
