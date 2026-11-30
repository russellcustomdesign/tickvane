// Block `venue-selection` (M1 scope): greeting, language choice, CEX column left, DEX column right.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { LOCALES, LOCALE_LABELS } from "../blocks/localization/index.ts";
import { loadVenues, type VenueCard } from "./feed.ts";
import { useI18n } from "./i18n.tsx";
import { LogoMark } from "./Logo.tsx";

/** Venues whose public market data already works in this build. */
const PREVIEW = new Set(["coinbase", "kraken"]);

/** `onOpen` opens the venue in a window of its own: "opened", "already_open" (its window is open now) or "same_window". */
export function Welcome({ onOpen }: { onOpen: (venue: string) => Promise<string> }) {
  const { t, locale, setLocale } = useI18n();
  const [venues, setVenues] = useState<VenueCard[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // venues open in their windows now, and what the last «Открыть» did
  const [openNow, setOpenNow] = useState<string[]>([]);
  const [note, setNote] = useState<Record<string, string>>({});
  useEffect(() => { loadVenues().then(setVenues).catch((e) => setError(String(e))); }, []);
  useEffect(() => {
    const read = () => invoke<string>("venue_self").then((r) => setOpenNow((JSON.parse(r) as { open?: string[] }).open ?? [])).catch(() => undefined);
    void read();
    const id = setInterval(read, 3000);
    return () => clearInterval(id);
  }, []);
  const go = (id: string) => onOpen(id).then((r) => setNote((n) => ({ ...n, [id]: r }))).catch((e) => setNote((n) => ({ ...n, [id]: String(e) })));

  const card = (v: VenueCard) => {
    const preview = PREVIEW.has(v.id);
    const stateLabel = preview ? t("venue.state.preview") : t(`venue.state.${v.state}`);
    return (
      <article key={v.id} className={`venue-card ${preview ? "open" : "planned"}`}>
        <header><h3>{v.name}</h3><span className={`chip ${preview ? "chip-ok" : "chip-muted"}`}>{stateLabel}</span></header>
        <p className="muted">{t("venue.markets", { list: [...new Set(v.markets)].map((m) => t(`market.${m}`)).join(" · ") })}</p>
        <p className="muted small">{preview ? t("venue.conn.public_only") : t("venue.unavailable.planned")}</p>
        <div className="row">
          <button type="button" className="primary venue-open" disabled={!preview} onClick={() => void go(v.id)}>{t("venue.open")}</button>
          {openNow.includes(v.id) && <span className="chip chip-ok venue-running" title={t("venue.running.hint")}>● {t("venue.running")}</span>}
          {note[v.id] && note[v.id] !== "same_window" && <span className="muted small">{note[v.id] === "opened" ? t("venue.opened") : note[v.id] === "already_open" ? t("venue.already_open") : note[v.id]}</span>}
        </div>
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
