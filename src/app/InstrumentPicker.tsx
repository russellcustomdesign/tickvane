// Block `instrument-discovery` (M1 scope): search Coinbase spot products by symbol or name; favourites on top.
import { useEffect, useMemo, useRef, useState } from "react";
import type { ProductRow } from "./feed.ts";
import { filterProducts, nextSort, pctToRatio, sortProducts, usdRates, usdVolume, type SortDir, type SortKey } from "./search.ts";
import { percent, price, scaleOf } from "./format.ts";
import { useI18n } from "./i18n.tsx";

interface Props {
  current: string;
  products: ProductRow[] | null;
  error: string | null;
  favorites: string[];
  onPick: (id: string) => void;
  onToggleFavorite: (id: string) => void;
  /** button text (default: the current pair) */
  label?: string;
  buttonTitle?: string;
}

// remembered while the app runs (closing and reopening the list keeps the order)
let lastSort: { key: SortKey; dir: SortDir } | null = null;
/** quote currency filter of the spot list (remembered while the app runs) */
let lastQuote: "all" | "USD" | "USDC" = "all";

export function InstrumentPicker({ current, products, error, favorites, onPick, onToggleFavorite, label, buttonTitle }: Props) {
  const { t, locale } = useI18n();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [onlyFav, setOnlyFav] = useState(false);
  const [sort, setSortState] = useState(lastSort);
  const setSort = (v: typeof sort) => { lastSort = v; setSortState(v); };
  const [quote, setQuoteState] = useState(lastQuote);
  const setQuote = (v: typeof quote) => { lastQuote = v; setQuoteState(v); };
  // by the pair id: Coinbase may report USDC books with the quote "USD"
  const hasUsdc = useMemo(() => (products ?? []).some((p) => p.id.endsWith("-USDC")), [products]);
  const input = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => { if (open) input.current?.focus(); }, [open]);
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => { if (box.current && !box.current.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);

  const rates = useMemo(() => usdRates(products ?? []), [products]);
  const all = useMemo(() => {
    const byQuote = hasUsdc && quote !== "all" ? (products ?? []).filter((p) => p.id.endsWith(`-${quote}`)) : products ?? [];
    const found = filterProducts(byQuote, query, favorites, onlyFav, Infinity);
    return sort ? sortProducts(found, sort.key, sort.dir, rates) : found;
  }, [products, query, favorites, onlyFav, sort, rates, quote, hasUsdc]);
  const usd = useMemo(() => new Intl.NumberFormat(locale, { style: "currency", currency: "USD", notation: "compact", maximumFractionDigits: 1 }), [locale]);
  const matched = all.length;
  const rows = all;
  // Virtualized list: all pairs are searchable and scrollable; only the visible rows are rendered.
  const ROW = 34, OVERSCAN = 8;
  const list = useRef<HTMLUListElement>(null);
  const [scroll, setScroll] = useState({ top: 0, height: 440 });
  useEffect(() => { list.current?.scrollTo({ top: 0 }); setScroll((s) => ({ ...s, top: 0 })); }, [query, onlyFav, sort, quote]);
  const first = Math.max(0, Math.floor(scroll.top / ROW) - OVERSCAN);
  const last = Math.min(rows.length, Math.ceil((scroll.top + scroll.height) / ROW) + OVERSCAN);
  const visible = rows.slice(first, last);
  const pick = (p: ProductRow) => { if (p.disabled) return; onPick(p.id); setOpen(false); setQuery(""); };

  return (
    <div className="picker" ref={box}>
      <button type="button" className="picker-btn" aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen((o) => !o)} title={buttonTitle} aria-label={buttonTitle}>
        {label ?? <>{current} <span aria-hidden="true">▾</span></>}
      </button>
      {open && (
        <div className="picker-pop" role="dialog" aria-label={t("workspace.instrument")}>
          <div className="picker-top">
            <label className="sr" htmlFor="instrument-search">{t("search.placeholder")}</label>
            <input id="instrument-search" ref={input} value={query} placeholder={t("search.placeholder")}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => { if (e.key === "Escape") setOpen(false); if (e.key === "Enter" && rows[0]) pick(rows[0]); }} />
            <button type="button" className={`ghost ${onlyFav ? "on" : ""}`} aria-pressed={onlyFav} onClick={() => setOnlyFav((v) => !v)}>★ {t("search.favorites")}</button>
            {hasUsdc && (
              <span className="quote-filter" role="group" aria-label={t("search.quote")}>
                {(["all", "USD", "USDC"] as const).map((q) => <button key={q} type="button" className={`ghost small q-${q} ${quote === q ? "on" : ""}`} aria-pressed={quote === q} onClick={() => setQuote(q)}>{q === "all" ? t("search.quote_all") : q}</button>)}
              </span>
            )}
          </div>
          <div className="picker-meta small">
            <span className="muted count">{error ? t("search.failed", { detail: error }) : !products ? t("search.loading") : t("search.results", { count: matched })}</span>
            {(["volume", "price", "change"] as const).map((k) => {
              const on = sort?.key === k;
              return (
                <button key={k} type="button" className={`sort sort-${k} ${on ? "on" : ""}`} title={t("search.sort.hint")}
                  aria-pressed={on} aria-label={`${t(`search.sort.${k}`)}${on ? (sort!.dir === "desc" ? " ↓" : " ↑") : ""}`}
                  onClick={() => setSort(nextSort(sort, k))}>
                  {t(`search.sort.${k}`)} <span aria-hidden="true">{on ? (sort!.dir === "desc" ? "▼" : "▲") : "↕"}</span>
                </button>
              );
            })}
          </div>
          <ul className="picker-list" role="listbox" aria-label={t("workspace.instrument")} ref={list}
            onScroll={(e) => { const el = e.currentTarget; setScroll({ top: el.scrollTop, height: el.clientHeight }); }}>
            {rows.length === 0 && products && <li className="muted pad">{t("search.no_results", { query })}</li>}
            {first > 0 && <li aria-hidden="true" style={{ height: first * ROW }} />}
            {visible.map((p) => {
              const fav = favorites.includes(p.id);
              const chg = p.change_pct;
              return (
                <li key={p.id} role="option" aria-selected={p.id === current} className={`picker-row ${p.disabled ? "disabled" : ""} ${p.id === current ? "current" : ""}`}>
                  <button type="button" className="star" aria-label={fav ? t("search.remove_favorite") : t("search.add_favorite")} aria-pressed={fav} onClick={() => onToggleFavorite(p.id)}>{fav ? "★" : "☆"}</button>
                  <button type="button" className="pick" disabled={p.disabled} onClick={() => pick(p)}>
                    {p.market === "futures"
                      ? <span className="sym">{p.base}<span className="muted"> PERP</span></span>
                      : <span className="sym">{p.id.split("-")[0]}<span className="muted">-{p.id.split("-")[1] ?? ""}</span></span>}
                    <span className="name muted">{p.disabled ? t("search.disabled") : p.market === "futures" ? `${p.name} · ${t("futures.contract", { size: p.contract_size ?? "?", base: p.base })}` : p.name}</span>
                    <span className="vol">{(() => { const v = usdVolume(p, rates); return v === null ? "—" : usd.format(v); })()}</span>
                    <span className="px">{price(locale, p.price, p.quote_inc ? scaleOf(p.quote_inc) : undefined)}</span>
                    <span className={`chg ${chg && chg.startsWith("-") ? "neg" : "pos"}`}>{chg === null ? "—" : percent(locale, pctToRatio(chg))}</span>
                  </button>
                </li>
              );
            })}
            {last < rows.length && <li aria-hidden="true" style={{ height: (rows.length - last) * ROW }} />}
          </ul>
        </div>
      )}
    </div>
  );
}
