// Strategy search pane (Strategies window): the app downloads Coinbase 5-minute candles of the chosen pairs, tests
// every built-in strategy variant (entry rule × TP/SL) and shows the best ones that won ≥ 70 % of trades AND made
// money after fees in both the train part and the check part of the period. The owner saves them with one click.
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useI18n } from "./i18n.tsx";
import { strategyApi } from "./strategies.ts";
import { isFutures, pairLabel, type Market, type ProductRow } from "./feed.ts";
import { SEARCH_PAIRS, searchDoc, type SearchReport, type SearchScore, type StrategyDoc } from "./strategy-logic.ts";

interface Props {
  product: string;
  incs: (pair: string) => { base: string; quote: string; contract?: string } | null;
  onSaved: (docs: StrategyDoc[]) => void;
  /** spot: the usual pairs; futures: the busiest perpetual futures (longs and shorts, futures fees) */
  market: Market;
  products: ProductRow[] | null;
}

const DEFAULT_INCS: Record<string, [string, string]> = { "BTC-USD": ["0.00000001", "0.01"], "ETH-USD": ["0.00000001", "0.01"], "SOL-USD": ["0.00000001", "0.01"], "XRP-USD": ["0.000001", "0.0001"], "DOGE-USD": ["0.1", "0.00001"] };

export function StrategySearch({ product, incs, onSaved, market, products }: Props) {
  const { t, locale } = useI18n();
  const futList = market === "futures" ? (products ?? []).filter((p) => p.market === "futures" && !p.disabled).slice(0, 6).map((p) => p.id) : [];
  const [pairs, setPairs] = useState<string[]>(() => market === "futures" ? Array.from(new Set([...futList.slice(0, 3), ...(isFutures(product) ? [product] : [])])) : Array.from(new Set([...SEARCH_PAIRS.slice(0, 3), product])));
  // the futures list arrives after the pane opens
  const futKey = futList.join(",");
  useEffect(() => { if (market === "futures" && pairs.length === 0 && futList.length) setPairs(futList.slice(0, 3)); }, [futKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const [days, setDays] = useState(60);
  const [minWin, setMinWin] = useState(70);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<{ phase: string; done: number; total: number; pair: string } | null>(null);
  const [report, setReport] = useState<SearchReport | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [saved, setSaved] = useState<string[]>([]);
  useEffect(() => {
    let off: (() => void) | null = null;
    let alive = true;
    void listen<string>("strategy://search", (e) => { try { setProgress(JSON.parse(e.payload)); } catch { /* ignore */ } }).then((u) => { if (alive) off = u; else u(); });
    return () => { alive = false; off?.(); };
  }, []);
  const all = market === "futures" ? Array.from(new Set([...futList, ...(isFutures(product) ? [product] : [])])) : Array.from(new Set([...SEARCH_PAIRS, ...(isFutures(product) ? [] : [product])]));
  const run = () => {
    setBusy(true); setErr(null); setReport(null); setSaved([]); setProgress(null);
    const list = pairs.map((p) => { const i = incs(p); const d = DEFAULT_INCS[p] ?? ["0.00000001", "0.01"]; return [p, i?.base ?? d[0], i?.quote ?? d[1], isFutures(p) ? i?.contract ?? "" : ""] as [string, string, string, string]; });
    strategyApi.search(list, days, minWin).then(setReport).catch((e) => setErr(typeof e === "string" ? e : String(e))).finally(() => setBusy(false));
  };
  const n = (x: number, d = 1) => x.toLocaleString(locale, { maximumFractionDigits: d });
  const save = async (xs: SearchScore[]) => {
    const docs: StrategyDoc[] = [];
    for (const s of xs) { try { docs.push(await strategyApi.save(searchDoc(s, t, locale, report?.days ?? days, pairLabel(s.product)))); } catch (e) { setErr(String(e)); } }
    setSaved((v) => [...v, ...docs.map((d) => d.id)]);
    onSaved(docs);
  };
  const row = (s: SearchScore, pick: boolean) => {
    const id = searchDoc(s, t, locale, 0).id;
    return (
      <tr key={`${s.family}${s.product}${s.tf}${s.strategy.tp_pct}${s.strategy.sl_pct}`}>
        <td>{s.strategy.side === "short" ? <span className="down">▼ </span> : <span className="up">▲ </span>}{t(`search.family.${s.family}`)}<div className="muted small">{pairLabel(s.product)} · {t(`strat.tf.${s.tf}`)} · TP {n(s.strategy.tp_pct ?? 0)} % / SL {n(s.strategy.sl_pct ?? 0)} %</div></td>
        <td className="r"><b className={s.all.win_rate >= (report?.min_win ?? 70) ? "up" : ""}>{n(s.all.win_rate)} %</b><div className="muted small">{s.all.trades}</div></td>
        <td className="r">{n(s.train.win_rate)} %<div className="muted small">{s.train.trades}</div></td>
        <td className="r">{n(s.check.win_rate)} %<div className="muted small">{s.check.trades}</div></td>
        <td className={`r ${s.all.net >= 0 ? "up" : "down"}`}>{s.all.net >= 0 ? "+" : ""}{n(s.all.net, 2)}<div className="muted small">{(s.all.ret ?? 0) >= 0 ? "+" : ""}{n(s.all.ret ?? 0, 1)} %</div></td>
        <td className="r">{pick && (saved.includes(id) ? <span className="muted small">✓ {t("search.saved")}</span> : <button type="button" className="ghost small" onClick={() => void save([s])}>{t("search.save")}</button>)}</td>
      </tr>
    );
  };
  const head = <thead><tr><th>{t("search.col.strategy")}</th><th className="r">{t("search.col.win")}</th><th className="r">{t("search.col.train")}</th><th className="r">{t("search.col.check")}</th><th className="r">{t("search.col.net")}</th><th /></tr></thead>;
  return (
    <section className="strat-edit search-pane">
      <h3>🔍 {t("search.title")} · {t(market === "futures" ? "mode.futures" : "market.spot")}</h3>
      <p className="muted small">{t("search.help")}</p>
      <p className="small search-market">{t(market === "futures" ? "search.market.futures" : "search.market.spot")}</p>
      <div className="row wrap">
        <fieldset className="pairs"><legend>{t("search.pairs")}</legend>
          {all.length === 0 && <span className="muted small">{t("search.loading_pairs")}</span>}
          {all.map((p) => <label key={p} className="check"><input type="checkbox" checked={pairs.includes(p)} onChange={(e) => setPairs(e.target.checked ? [...pairs, p] : pairs.filter((x) => x !== p))} /> {pairLabel(p)}</label>)}
        </fieldset>
        <label>{t("search.days")}<select value={days} onChange={(e) => setDays(+e.target.value)}>{[30, 60, 90].map((d) => <option key={d} value={d}>{t("search.days_n", { n: d })}</option>)}</select></label>
        <label>{t("search.min_win")}<select value={minWin} onChange={(e) => setMinWin(+e.target.value)}>{[60, 65, 70, 75, 80].map((d) => <option key={d} value={d}>{d} %</option>)}</select></label>
        <button type="button" className="primary search-run" disabled={busy || pairs.length === 0} onClick={run}>{busy ? t("search.running") : `▶ ${t("search.run")}`}</button>
      </div>
      {busy && progress && (
        <div className="search-progress">
          <div className="bar"><i style={{ width: `${progress.total ? Math.round((progress.done / progress.total) * 100) : 0}%` }} /></div>
          <span className="muted small">{t(`search.phase.${progress.phase}`, { pair: progress.pair, done: progress.done, total: progress.total })}</span>
        </div>
      )}
      {err && <p className="small down">{t("search.error", { error: err })}</p>}
      {report && <>
        <p className="small">{t("search.summary", { tested: report.tested, days: report.days, found: report.picked.length, win: report.min_win })}</p>
        {report.picked.length > 0 && <>
          <table className="tbl search-tbl">{head}<tbody>{report.picked.map((s) => row(s, true))}</tbody></table>
          {report.picked.some((s) => !saved.includes(searchDoc(s, t, locale, 0).id)) && <button type="button" className="primary small search-save-all" onClick={() => void save(report.picked.filter((s) => !saved.includes(searchDoc(s, t, locale, 0).id)))}>{t("search.save_all", { count: report.picked.length })}</button>}
        </>}
        {report.picked.length < 5 && <p className="muted small">{t("search.not_enough", { win: report.min_win })}</p>}
        {report.near.length > 0 && <>
          <h4>{t("search.near")}</h4>
          <table className="tbl search-tbl near">{head}<tbody>{report.near.map((s) => row(s, s.all.net > 0))}</tbody></table>
        </>}
        <p className="muted small">{t("search.warning")}</p>
      </>}
    </section>
  );
}
