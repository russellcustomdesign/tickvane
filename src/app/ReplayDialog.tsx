// Replay: pick a recorded day of a pair (recordings in %APPDATA%\Tickvane\recordings).
import { useEffect, useState } from "react";
import { useI18n } from "./i18n.tsx";
import { replayApi, type RecordedDay } from "./demo.ts";

interface Props { onClose: () => void; onPick: (product: string, day: string) => void }

export function ReplayDialog({ onClose, onPick }: Props) {
  const { t, locale } = useI18n();
  const [days, setDays] = useState<RecordedDay[] | null>(null);
  const [error, setError] = useState(false);
  useEffect(() => { replayApi.days().then(setDays).catch(() => setError(true)); }, []);
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  const mb = (b: number) => (b / 1_048_576).toLocaleString(locale, { maximumFractionDigits: 1, minimumFractionDigits: 1 });
  return (
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal replay-dialog" role="dialog" aria-modal="true" aria-label={t("replay.title")}>
        <div className="modal-head"><h2>{t("replay.title")}</h2><button type="button" className="ghost" onClick={onClose} aria-label={t("settings.close")}>×</button></div>
        <div className="replay-list">
          <p className="muted small">{t("replay.help")}</p>
          {error && <p className="small down">{t("replay.error")}</p>}
          {days !== null && days.length === 0 && <p className="muted">{t("replay.empty")}</p>}
          {days !== null && days.length > 0 && (
            <table className="tbl">
              <thead><tr><th>{t("replay.col.pair")}</th><th>{t("replay.col.day")}</th><th className="r">{t("replay.col.trades")}</th><th className="r">{t("replay.col.book")}</th><th /></tr></thead>
              <tbody>{days.map((d) => (
                <tr key={`${d.product}/${d.day}`} className="replay-day">
                  <td>{d.product}</td><td>{d.day}</td>
                  <td className="r">{d.trade_bytes > 0 ? `${mb(d.trade_bytes)} ${t("replay.mb")}` : "—"}</td>
                  <td className="r">{d.book_bytes > 0 ? `${mb(d.book_bytes)} ${t("replay.mb")}` : t("replay.no_book")}</td>
                  <td className="r"><button type="button" className="primary small" onClick={() => onPick(d.product, d.day)}>▶ {t("replay.play")}</button></td>
                </tr>
              ))}</tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}
