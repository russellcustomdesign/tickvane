// Demo order ticket: buy / sell, market / limit, amount with 25-50-75-100 % shortcuts, fee-inclusive estimate.
import { useEffect, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { price as fmtPrice, size as fmtSize } from "./format.ts";
import { fmtMoney } from "./demo-logic.ts";
import { balanceOf, demoApi, errorCode, sizeForPercent, type DemoState } from "./demo.ts";

interface Props {
  product: string;
  state: DemoState | null;
  onState: (s: DemoState) => void;
  /** price clicked in the book / chart */
  picked: string | null;
  bestBid: string | null;
  bestAsk: string | null;
  baseInc: string | null;
  quoteInc: string | null;
}

export function DemoTicket({ product, state, onState, picked, bestBid, bestAsk, baseInc, quoteInc }: Props) {
  const { t, locale } = useI18n();
  const [base, quote] = product.split("-");
  const [side, setSide] = useState<"buy" | "sell">("buy");
  const [kind, setKind] = useState<"market" | "limit">("limit");
  const [px, setPx] = useState("");
  const [sz, setSz] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => { if (picked) { setPx(picked); setKind("limit"); } }, [picked]);
  useEffect(() => { setPx(""); setSz(""); setMsg(null); }, [product]);

  const qb = balanceOf(state, quote), bb = balanceOf(state, base);
  const taker = state?.fees.taker ?? "0", maker = state?.fees.maker ?? "0";
  const refPrice = kind === "limit" && px ? px : side === "buy" ? bestAsk : bestBid;
  const n = +sz * (refPrice ? +refPrice : 0); // estimate only
  // a limit order priced through the book fills at once, as taker
  const crosses = kind === "limit" && +px > 0 && (side === "buy" ? !!bestAsk && +px >= +bestAsk : !!bestBid && +px <= +bestBid);
  const feeRate = kind === "market" || crosses ? +taker : +maker;
  const fee = n * feeRate;
  const est = side === "buy" ? n + fee : n - fee;
  const ready = !!baseInc && !!quoteInc && +sz > 0 && (kind === "market" || +px > 0);

  const submit = async () => {
    if (!ready || busy) return;
    setBusy(true); setMsg(null);
    try {
      const s = await demoApi.place({ product, side, kind, price: kind === "limit" ? px.trim().replace(",", ".") : null, size: sz.trim().replace(",", "."), baseInc: baseInc!, quoteInc: quoteInc! });
      onState(s);
      setMsg({ ok: true, text: t("demo.placed") });
    } catch (e) {
      setMsg({ ok: false, text: t(`demo.error.${errorCode(e)}`) });
    } finally { setBusy(false); }
  };

  return (
    <form className="ticket" onSubmit={(e) => { e.preventDefault(); void submit(); }} aria-label={t("demo.ticket.title")}>
      <div className="seg two">
        <button type="button" className={`buy ${side === "buy" ? "on" : ""}`} aria-pressed={side === "buy"} onClick={() => setSide("buy")}>{t("demo.buy")}</button>
        <button type="button" className={`sell ${side === "sell" ? "on" : ""}`} aria-pressed={side === "sell"} onClick={() => setSide("sell")}>{t("demo.sell")}</button>
      </div>
      <div className="seg two small">
        <button type="button" className={kind === "limit" ? "on" : ""} aria-pressed={kind === "limit"} onClick={() => setKind("limit")}>{t("demo.type.limit")}</button>
        <button type="button" className={kind === "market" ? "on" : ""} aria-pressed={kind === "market"} onClick={() => setKind("market")}>{t("demo.type.market")}</button>
      </div>
      {kind === "limit" && (
        <label className="field"><span>{t("demo.price")} ({quote})</span>
          <input inputMode="decimal" value={px} onChange={(e) => setPx(e.target.value)} placeholder={t("demo.pick_hint")} name="price" autoComplete="off" />
        </label>
      )}
      <label className="field"><span>{t("demo.size", { asset: base })}</span>
        <input inputMode="decimal" value={sz} onChange={(e) => setSz(e.target.value)} name="size" autoComplete="off" />
      </label>
      <div className="pcts">
        {[25, 50, 75, 100].map((p) => (
          <button key={p} type="button" onClick={() => setSz(sizeForPercent(p, side, qb.available, bb.available, refPrice, taker, baseInc ?? "0.00000001"))}>{p}%</button>
        ))}
      </div>
      <div className="muted small">{t("demo.available", { amount: side === "buy" ? fmtMoney(locale, qb.available, quoteInc) : fmtSize(locale, bb.available), asset: side === "buy" ? quote : base })}</div>
      {n > 0 && <div className="small">{t("demo.estimate", { amount: fmtPrice(locale, est.toFixed(2)), asset: quote, fee: fmtPrice(locale, fee.toFixed(2)) })}</div>}
      <button type="submit" className={`submit ${side}`} disabled={!ready || busy}>{t(side === "buy" ? "demo.submit.buy" : "demo.submit.sell", { base })}</button>
      {msg && <div role="status" className={`small ${msg.ok ? "ok" : "bad"}`}>{msg.text}</div>}
    </form>
  );
}
