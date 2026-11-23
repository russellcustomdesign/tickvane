// Recent trades tape. Colour shows the price move versus the previous trade (up / down / same);
// Coinbase's own "side" is not interpreted until ASSUMPTIONS #9 is verified.
import type { ReactNode } from "react";
import type { WireTrade } from "./feed.ts";
import { clock, price, size, priceScale } from "./format.ts";
import { useI18n } from "./i18n.tsx";

export function Trades({ trades, timeZone, embedded = false }: { trades: WireTrade[]; timeZone: string; embedded?: boolean }) {
  const { t, locale } = useI18n();
  const scale = priceScale(trades.map((tr) => tr[2]));
  return (
    <Wrap embedded={embedded} label={t("trades.title")}>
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
    </Wrap>
  );
}

function Wrap({ embedded, label, children }: { embedded: boolean; label: string; children: ReactNode }) {
  if (embedded) return <div className="trades-embedded">{children}</div>;
  return <section className="panel trades" aria-label={label}><h2>{label}</h2>{children}</section>;
}
