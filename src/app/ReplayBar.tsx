// Replay controls under the trade bar: replay time, position in the day, pause, speed, leave.
import { useI18n } from "./i18n.tsx";
import { clock } from "./format.ts";
import { REPLAY_SPEEDS, type ReplayStatus } from "./demo.ts";

interface Props { status: ReplayStatus; timeZone: string; onControl: (c: { speed?: number; paused?: boolean; seekMs?: number }) => void; onExit: () => void }

export function ReplayBar({ status, timeZone, onControl, onExit }: Props) {
  const { t, locale } = useI18n();
  const start = status.start ?? 0, end = status.end ?? 0, now = status.clock ?? start;
  const span = Math.max(1, end - start);
  return (
    <div className="replay-bar" role="region" aria-label={t("replay.title")}>
      <span className="chip replay-chip">⏪ {t("replay.badge")}</span>
      <b>{status.product}</b>
      <span className="muted">{status.day} UTC</span>
      <span className="mono replay-clock">{clock(locale, now, timeZone)}</span>
      <button type="button" className="ghost small" onClick={() => onControl({ paused: !status.paused })} aria-label={status.paused ? t("replay.play") : t("replay.pause")}>
        {status.paused ? `▶ ${t("replay.play")}` : `⏸ ${t("replay.pause")}`}
      </button>
      <span className="presets" role="group" aria-label={t("replay.speed")}>
        {REPLAY_SPEEDS.map((s) => <button key={s} type="button" className={status.speed === s ? "on" : ""} onClick={() => onControl({ speed: s })}>×{s}</button>)}
      </span>
      <input className="replay-seek" type="range" min={0} max={1000} value={Math.round(((now - start) / span) * 1000)} aria-label={t("replay.seek")}
        onChange={(e) => onControl({ seekMs: start + Math.round((+e.target.value / 1000) * span) })} />
      <span className="muted small">{clock(locale, start, timeZone)} – {clock(locale, end, timeZone)}</span>
      {status.finished && <span className="small">{t("replay.finished")}</span>}
      {!status.has_book && <span className="small down" title={t("replay.no_book_hint")}>{t("replay.no_book")}</span>}
      <span className="spacer" />
      <button type="button" className="primary small" onClick={onExit}>{t("replay.exit")}</button>
    </div>
  );
}
