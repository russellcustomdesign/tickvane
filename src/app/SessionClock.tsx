// Clock in the chosen time zone + current trading session(s), the next one and a countdown to it.
import { useEffect, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { countdown, sessionState } from "./sessions.ts";
import { zoneName } from "./format.ts";

export function SessionClock({ timeZone }: { timeZone: string }) {
  const { t, locale } = useI18n();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => { const id = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(id); }, []);
  const clock = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false, timeZone }).format(now);
  const hm = (ms: number) => new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", hour12: false, timeZone }).format(ms);
  const left = (ms: number) => {
    const c = countdown(ms);
    return c.d > 0 ? t("session.in_dhm", { d: c.d, h: c.h, m: c.m }) : c.h > 0 ? t("session.in_hm", { h: c.h, m: String(c.m).padStart(2, "0") }) : t("session.in_ms", { m: c.m, s: String(c.s).padStart(2, "0") });
  };
  const { active, next } = sessionState(now);
  return (
    <div className="sessions" aria-live="off">
      {active.length > 0
        ? active.map((s) => <span key={s.id + s.open} className={`session on ${s.id}`} title={t("session.until", { time: hm(s.close) })}>● {t(`session.${s.id}`)} <span className="muted">{t("session.closes", { left: left(s.close - now) })}</span></span>)
        : <span className="session muted">{t("session.none")}</span>}
      {next && <span className="session next">{t("session.next", { name: t(`session.${next.id}`), time: hm(next.open) })} <b>{left(next.open - now)}</b></span>}
      <span className="clock" title={t("app.timezone", { zone: zoneName(locale, timeZone) })}><b>{clock}</b> <span className="muted">{zoneName(locale, timeZone)}</span></span>
    </div>
  );
}
