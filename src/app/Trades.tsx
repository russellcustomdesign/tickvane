// Recent trades tape. Colour shows the price move versus the previous trade (up / down / same);
// Coinbase's own "side" is not interpreted until ASSUMPTIONS #9 is verified.
import type { WireTrade } from "./feed.ts";
import { clock, price, size, priceScale } from "./format.ts";
import { useI18n } from "./i18n.tsx";

export function Trades({ trades, timeZone }: { trades: WireTrade[]; timeZone: string }) {
  const { t, locale } = useI18n();
  const scale = priceScale(trades.map((tr) => tr[2]));
  return (
    <section className="panel trades" aria-label={t("trades.title")}>
      <h2>{t("trades.title")}</h2>
      <div className="trades-head"><span>{t("trades.time")}</span><span>{t("trades.price")}</span><span>{t("trades.size")}</span></div>
      <div className="trades-body">
        {trades.map((tr, i) => {
          const prev = trades[i + 1];
          const dir = !prev ? "flat" : Number(tr[2]) > Number(prev[2]) ? "up" : Number(tr[2]) < Number(prev[2]) ? "down" : "flat";
          return (
            <div className="trade-row" key={tr[0]}>
              <span className="muted">{clock(locale, tr[1], timeZone, true)}</span>
              <span className={dir}>{price(locale, tr[2], scale)}</span>
              <span>{size(locale, tr[3])}</span>
            </div>
          );
        })}
      </div>
    </section>
  );
}
