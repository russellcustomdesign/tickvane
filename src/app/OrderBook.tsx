// Block `orderbook-view` (M1 scope): up to 100 levels per side (scroll each half), bars by level size so large
// orders stand out (≥ 4 × median are bold), cumulative total column, spread, imbalance (top 20), integrity.
import type { WireSnapshot, WireLevel } from "./feed.ts";
import { price, size, percent, spreadPercent, priceScale } from "./format.ts";
import { useI18n } from "./i18n.tsx";
import type { ChartHover, ChartMouse } from "./chartTrade.ts";
import { useEffect, useRef } from "react";
import { BookWatch, depth as bookDepth, slippage, type Lvl } from "./book-logic.ts";
import { compact } from "./market-logic.ts";

function Rows({ levels, side, maxSize, bigFrom, scale, onPick, onTrade, mine, onHover }: { levels: WireLevel[]; side: "bid" | "ask"; maxSize: number; bigFrom: number; scale: number; onPick: (p: string) => void; onTrade?: ChartMouse; mine?: Map<string, number>; onHover?: ChartHover }) {
  const { locale } = useI18n();
  return (
    <>
      {levels.map((l) => {
        const sz = +l[1]; // bar geometry only
        const w = maxSize > 0 ? Math.min(100, (sz / maxSize) * 100) : 0;
        return (
          <button type="button" key={side + l[0]} className={`book-row ${side} ${sz >= bigFrom ? "big" : ""} ${mine?.has(String(+l[0])) ? "mine" : ""}`}
            onClick={(e) => { if (onTrade?.("click", e, +l[0])) return; onPick(l[0]); }}
            onDoubleClick={(e) => { onTrade?.("dblclick", e, +l[0]); }}
            onMouseEnter={() => onHover?.(+l[0])} onMouseLeave={() => onHover?.(null)}
            onContextMenu={(e) => { e.preventDefault(); onTrade?.("rightclick", e, +l[0]); }}
            title={mine?.has(String(+l[0])) ? `▶ ${mine.get(String(+l[0]))}` : undefined}>
            <span className="px">{price(locale, l[0], scale)}</span>
            <span className="sz">{size(locale, l[1])}</span>
            <span className="cum">{size(locale, l[2], 4)}</span>
            <span className="depth" style={{ width: `${w}%` }} />
          </button>
        );
      })}
    </>
  );
}

/** Depth (±0.5 % / ±1 %), slippage of our order size, and walls pulled / eaten / icebergs, under the spread. */
function BookStats({ snap, mult, orderQuote, watch }: { snap: WireSnapshot; mult: number; orderQuote: number; watch: BookWatch }) {
  const { t, locale } = useI18n();
  const mid = snap.book.mid ? +snap.book.mid : 0;
  if (!(mid > 0)) return null;
  // the ±1.5 % grid of the tick chart when it comes, else the visible levels
  const src = snap.depth ?? { step: "", bids: snap.book.bids.map((l) => [l[0], l[1]] as [string, string]), asks: snap.book.asks.map((l) => [l[0], l[1]] as [string, string]) };
  const bids: Lvl[] = src.bids.map(([p, s]) => [+p, +s] as Lvl).filter(([p, s]) => p > 0 && s > 0).sort((a, b) => b[0] - a[0]);
  const asks: Lvl[] = src.asks.map(([p, s]) => [+p, +s] as Lvl).filter(([p, s]) => p > 0 && s > 0).sort((a, b) => a[0] - b[0]);
  watch.update(bids, asks, mid, snap.ticks ?? [], Date.now(), mult, src.step ? +src.step : 0);
  const d = bookDepth(bids, asks, mid, mult);
  const n = (x: number) => compact(x, locale);
  const pct = (x: number | null) => (x === null ? t("book.slip_thin") : `${x.toFixed(3)}%`);
  const side = (s: "bid" | "ask") => t(s === "bid" ? "book.wall_bid" : "book.wall_ask");
  return (
    <div className="book-stats small">
      <div title={t("book.depth_hint")}>{t("book.depth", { b05: n(d.bid05), a05: n(d.ask05), b1: n(d.bid1), a1: n(d.ask1) })}</div>
      {orderQuote > 0 && <div title={t("book.slip_hint")}>{t("book.slip", { size: n(orderQuote), buy: pct(slippage(asks, orderQuote, mult)), sell: pct(slippage(bids, orderQuote, mult)) })}</div>}
      {watch.events.slice(0, 3).map((e) => (
        <div key={`${e.kind}${e.price}${e.at}`} className={`book-ev ${e.kind}`} title={t(`book.ev_hint.${e.kind}`)}>
          {t(`book.ev.${e.kind}`, { side: side(e.side), price: String(e.price), value: n(e.value), ratio: (e.ratio ?? 0).toFixed(1) })}
          <span className="muted"> · {new Date(e.at).toLocaleTimeString(locale)}</span>
        </div>
      ))}
    </div>
  );
}

export function OrderBook({ snap, onPick, steps, step, onStep, onTrade, mine, onHover, mult = 1, orderQuote = 0 }: { snap: WireSnapshot | null; onPick: (p: string) => void; steps: string[]; step: string; onStep: (s: string) => void; onTrade?: ChartMouse; mine?: Map<string, number>; onHover?: ChartHover; mult?: number; orderQuote?: number }) {
  const { t, locale } = useI18n();
  const watch = useRef(new BookWatch());
  const pair = useRef("");
  if (snap && snap.instrument !== pair.current) { pair.current = snap.instrument; watch.current = new BookWatch(); }
  // both halves stay at the spread (best ask at the bottom of the asks, best bid at the top of the bids) unless the
  // mouse is over that half: a half scrolled away earlier hid the best levels and made the spread look wider
  const asksRef = useRef<HTMLDivElement>(null), bidsRef = useRef<HTMLDivElement>(null);
  const hold = useRef<"asks" | "bids" | null>(null);
  useEffect(() => {
    const a = asksRef.current, b = bidsRef.current;
    // asks are flex column-reverse: scrollTop 0 is the bottom (best ask); scrolled up it goes negative
    if (a && hold.current !== "asks" && a.scrollTop !== 0) a.scrollTop = 0;
    if (b && hold.current !== "bids" && b.scrollTop !== 0) b.scrollTop = 0;
  });
  const stepSelect = steps.length > 0 && (
    <label className="step">
      <span className="muted small">{t("book.aggregation")}</span>
      <select value={step} onChange={(e) => onStep(e.target.value)} aria-label={t("book.aggregation")}>
        <option value="">{t("book.step_raw")}</option>
        {steps.map((s) => <option key={s} value={s}>{price(locale, s)}</option>)}
      </select>
    </label>
  );
  const head = <div className="panel-head"><h2>{t("book.title")}</h2>{stepSelect}</div>;
  if (!snap || (snap.book.bids.length === 0 && snap.book.asks.length === 0)) {
    return <section className="panel book">{head}<p className="muted pad">{t("book.waiting")}</p></section>;
  }
  const { bids, asks, spread, mid, imbalance } = snap.book;
  const sizes = [...bids, ...asks].map((l) => +l[1]).sort((a, b) => a - b);
  const maxSize = sizes[sizes.length - 1] ?? 0;
  const bigFrom = (sizes[sizes.length >> 1] ?? 0) * 4 || Infinity;
  const synced = snap.integrity === "synced";
  const scale = priceScale([...bids.map((l) => l[0]), ...asks.map((l) => l[0]), spread]);
  return (
    <section className="panel book" aria-label={t("book.title")}>
      {head}
      {!synced && <div className="banner warn" role="status">{t("book.integrity_lost")}</div>}
      <div className="book-head"><span>{t("book.price")}</span><span>{t("book.size")}</span><span>{t("book.total")}</span></div>
      <div className={`book-body ${synced ? "" : "dim"}`}>
        <div className="asks" ref={asksRef} onMouseEnter={() => { hold.current = "asks"; }} onMouseLeave={() => { hold.current = null; }} tabIndex={0} aria-label={t("book.asks")}><Rows levels={asks} side="ask" maxSize={maxSize} bigFrom={bigFrom} scale={scale} onPick={onPick} onTrade={onTrade} mine={mine} onHover={onHover} /></div>
        <div className="book-mid">
          <span>{t("book.spread_short")}: <b>{price(locale, spread, scale)}</b> ({spreadPercent(locale, spread, mid)})</span>
          <span>{t("book.imbalance_short")}: <b className={imbalance && imbalance.startsWith("-") ? "neg" : "pos"}>{percent(locale, imbalance)}</b></span>
        </div>
        <BookStats snap={snap} mult={mult} orderQuote={orderQuote} watch={watch.current} />
        <div className="bids" ref={bidsRef} onMouseEnter={() => { hold.current = "bids"; }} onMouseLeave={() => { hold.current = null; }} tabIndex={0} aria-label={t("book.bids")}><Rows levels={bids} side="bid" maxSize={maxSize} bigFrom={bigFrom} scale={scale} onPick={onPick} onTrade={onTrade} mine={mine} onHover={onHover} /></div>
      </div>
    </section>
  );
}
