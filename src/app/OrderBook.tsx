// Block `orderbook-view` (M1 scope): up to 100 levels per side (scroll each half), bars by level size so large
// orders stand out (≥ 4 × median are bold), cumulative total column, spread, imbalance (top 20), integrity.
import type { WireSnapshot, WireLevel } from "./feed.ts";
import { price, size, percent, spreadPercent, priceScale } from "./format.ts";
import { useI18n } from "./i18n.tsx";
import type { ChartHover, ChartMouse } from "./chartTrade.ts";
import { useEffect, useRef } from "react";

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

export function OrderBook({ snap, onPick, steps, step, onStep, onTrade, mine, onHover }: { snap: WireSnapshot | null; onPick: (p: string) => void; steps: string[]; step: string; onStep: (s: string) => void; onTrade?: ChartMouse; mine?: Map<string, number>; onHover?: ChartHover }) {
  const { t, locale } = useI18n();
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
        <div className="bids" ref={bidsRef} onMouseEnter={() => { hold.current = "bids"; }} onMouseLeave={() => { hold.current = null; }} tabIndex={0} aria-label={t("book.bids")}><Rows levels={bids} side="bid" maxSize={maxSize} bigFrom={bigFrom} scale={scale} onPick={onPick} onTrade={onTrade} mine={mine} onHover={onHover} /></div>
      </div>
    </section>
  );
}
