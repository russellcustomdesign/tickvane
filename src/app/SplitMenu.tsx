// Split a position into parts (to close it piece by piece). Opens from the Positions tab or by clicking the
// position's entry line on the chart.
import { useEffect, useRef, useState } from "react";
import { useI18n } from "./i18n.tsx";

interface Props { id: number; qty: string; base: string; x: number; y: number; onSplit: (parts: number) => void; onClose: () => void; onClosePosition?: () => void }

export function SplitMenu({ id, qty, base, x, y, onSplit, onClose, onClosePosition }: Props) {
  const { t } = useI18n();
  const box = useRef<HTMLDivElement>(null);
  const [custom, setCustom] = useState("");
  useEffect(() => {
    const down = (e: MouseEvent) => { if (box.current && !box.current.contains(e.target as Node)) onClose(); };
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    document.addEventListener("mousedown", down); document.addEventListener("keydown", key);
    return () => { document.removeEventListener("mousedown", down); document.removeEventListener("keydown", key); };
  }, [onClose]);
  const left = Math.max(8, Math.min(x, window.innerWidth - 260)), top = Math.max(8, Math.min(y + 8, window.innerHeight - 170));
  const pick = (n: number) => { if (n >= 2 && n <= 20) { onSplit(n); onClose(); } };
  return (
    <div ref={box} className="split-menu" role="dialog" aria-label={t("split.title", { id })} style={{ left, top }}>
      <div className="split-head">{t("split.title", { id })} <span className="muted">· {qty} {base}</span></div>
      <div className="split-parts">
        {[2, 3, 4, 5, 6].map((n) => <button key={n} type="button" onClick={() => pick(n)}>{t("split.parts", { count: n })}</button>)}
      </div>
      <div className="split-custom">
        <input inputMode="numeric" value={custom} placeholder={t("split.other")} aria-label={t("split.other")} onChange={(e) => setCustom(e.target.value.replace(/\D/g, ""))}
          onKeyDown={(e) => { if (e.key === "Enter") pick(+custom); }} />
        <button type="button" className="ghost small" disabled={!(+custom >= 2 && +custom <= 20)} onClick={() => pick(+custom)}>OK</button>
        {onClosePosition && <button type="button" className="ghost small bad" onClick={() => { onClosePosition(); onClose(); }}>{t("demo.close_position")}</button>}
      </div>
      <p className="muted small">{t("split.hint")}</p>
    </div>
  );
}
