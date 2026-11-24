// «Анализ рынка»: every spot pair of one quote currency with volumes (24 h, 4 h, 5 min, 1 min), the largest buy /
// sell trade (1 min, 15 min, 1 h, 4 h) and the trend of the last 20 candles per timeframe as "short | −49°".
// Live: candles are built from every trade; the window reads the table every second. Click a pair to open it.
import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";
import { compact, sortRows, trendLabel, type ScanRow, type ScanTable, type ScanSort } from "./market-logic.ts";

interface Props { onClose: () => void; onOpenPair: (p: string) => void; timeZone: string }

let lastQuote: "USD" | "USDC" = "USD";
let lastSort: ScanSort = { key: "vol24", dir: "desc" };

const TF = ["1m", "5m", "15m", "1h", "4h", "1d"] as const;
const MAXW = ["1m", "15m", "1h", "4h"] as const;

export function MarketAnalysis({ onClose, onOpenPair, timeZone }: Props) {
  const { t, locale } = useI18n();
  const [quote, setQuoteState] = useState(lastQuote);
  const [data, setData] = useState<ScanTable | null>(null);
  const [err, setErr] = useState("");
  const [name, setName] = useState("");
  const [minVol, setMinVol] = useState("");
  const [sort, setSortState] = useState(lastSort);
  const setSort = (s: ScanSort) => { lastSort = s; setSortState(s); };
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
    return sortRows((data?.rows ?? []).filter((r) => (!q || r.id.includes(q)) && r.vol24 >= min), sort);
  }, [data, name, minVol, sort]);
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
  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal market-analysis" role="dialog" aria-modal="true" aria-label={t("scan.title")}>
        <div className="modal-head">
          <h2>{t("scan.title")}</h2>
          <span className="quote-filter" role="group">
            {(["USD", "USDC"] as const).map((q) => <button key={q} type="button" className={`ghost small q-${q} ${quote === q ? "on" : ""}`} onClick={() => setQuoteState(q)}>{q}</button>)}
          </span>
          <input className="scan-name" name="scan-name" placeholder={t("scan.filter")} value={name} onChange={(e) => setName(e.target.value)} />
          <label className="small muted">{t("scan.min_vol")}<input className="scan-vol" name="scan-vol" inputMode="decimal" value={minVol} placeholder="0" onChange={(e) => setMinVol(e.target.value)} /></label>
          <button type="button" className="primary small scan-refresh" onClick={refresh}>↻ {t("scan.refresh")}</button>
          <span className="spacer" />
          <button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button>
        </div>
        <p className="small muted scan-status">
          {err ? <span className="down">{err}</span> : data ? <>
            <span className={data.live ? "up" : "down"}>● {t(data.live ? "scan.live_on" : "scan.live_off")}</span> · {t("scan.status", { done: data.done, total: data.total, at: tm(data.now) })}
          </> : t("search.loading")}
          {data && data.rows.length > 0 && <> · {t("scan.max_since", { min: Math.max(0, ...data.rows.map((r) => r.span)) })}</>}
          {data?.error && <span className="down"> · {data.error}</span>}
        </p>
        <div className="scan-wrap">
          <table className="tbl scan-table">
            <thead>
              <tr>
                <th className="sortable" onClick={() => setSort({ key: "id", dir: sort.key === "id" && sort.dir === "asc" ? "desc" : "asc" })}>{t("scan.col.pair")}</th>
                {head("price", t("scan.col.price"))}{head("chg", "24h %")}
                {head("vol24", "24H vol")}{head("vol4h", "4H vol")}{head("vol5m", "5m vol")}{head("vol1m", "1m vol")}
                {MAXW.map((w, i) => head(`max${i}`, `${w} max`, t("scan.max_hint")))}
                {TF.map((w, i) => head(`trend${i}`, `trend ${w === "1d" ? "24h" : w}`, t("scan.trend_col_hint")))}
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.id}>
                  <td><button type="button" className="linklike pair-link" onClick={() => { onOpenPair(r.id); onClose(); }}>{r.id}</button></td>
                  <td className="r mono">{r.price.toLocaleString(locale, { maximumSignificantDigits: 6 })}</td>
                  <td className={`r mono ${r.chg > 0 ? "up" : r.chg < 0 ? "down" : ""}`}>{r.chg.toFixed(2)}%</td>
                  <td className="r mono">{n(r.vol24)}</td><td className="r mono">{n(r.vol4h)}</td><td className="r mono">{n(r.vol5m)}</td><td className="r mono">{n(r.vol1m)}</td>
                  {MAXW.map((_, i) => maxCell(r, i))}
                  {TF.map((_, i) => trendCell(r, i))}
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
