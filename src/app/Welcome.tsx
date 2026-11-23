// Block `venue-selection` (M1 scope): greeting, language choice, CEX column left, DEX column right.
import { useEffect, useState } from "react";
import { LOCALES, LOCALE_LABELS } from "../blocks/localization/index.ts";
import { loadVenues, type VenueCard } from "./feed.ts";
import { useI18n } from "./i18n.tsx";
import { LogoMark } from "./Logo.tsx";

/** Venues whose public market data already works in this build. */
const PREVIEW = new Set(["coinbase"]);

export function Welcome({ onOpen }: { onOpen: (venue: string) => void }) {
  const { t, locale, setLocale } = useI18n();
  const [venues, setVenues] = useState<VenueCard[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { loadVenues().then(setVenues).catch((e) => setError(String(e))); }, []);

  const card = (v: VenueCard) => {
    const preview = PREVIEW.has(v.id);
    const stateLabel = preview ? t("venue.state.preview") : t(`venue.state.${v.state}`);
    return (
      <article key={v.id} className={`venue-card ${preview ? "open" : "planned"}`}>
        <header><h3>{v.name}</h3><span className={`chip ${preview ? "chip-ok" : "chip-muted"}`}>{stateLabel}</span></header>
        <p className="muted">{t("venue.markets", { list: [...new Set(v.markets)].map((m) => t(`market.${m}`)).join(" · ") })}</p>
        <p className="muted small">{preview ? t("venue.conn.public_only") : t("venue.unavailable.planned")}</p>
        <button type="button" className="primary" disabled={!preview} onClick={() => onOpen(v.id)}>{t("venue.open")}</button>
      </article>
    );
  };

  return (
    <main className="welcome">
      <header className="welcome-top">
        <div className="brand"><LogoMark size={44} /><div><h1>{t("app.title")}</h1><p className="muted small">{t("app.tagline")}</p></div></div>
        <div className="lang" role="group" aria-label={t("welcome.language")}>
          {LOCALES.map((l) => (
            <button type="button" key={l} className={l === locale ? "on" : ""} aria-pressed={l === locale} onClick={() => setLocale(l)}>{LOCALE_LABELS[l]}</button>
          ))}
        </div>
      </header>
      <p className="greeting">{t("welcome.greeting")}</p>
      <div className="disclaimer" role="note"><b>{t("risk.disclaimer.title")}.</b> {t("risk.disclaimer.body")}</div>
      {error && <div className="banner warn">{error}</div>}
      <div className="venue-columns">
        <section><h2>{t("welcome.cex")}</h2>{venues?.filter((v) => v.kind === "cex").map(card)}</section>
        <section><h2>{t("welcome.dex")}</h2>{venues?.filter((v) => v.kind === "dex").map(card)}</section>
      </div>
    </main>
  );
}
