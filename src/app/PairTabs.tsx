// Open pairs as tabs (block `workspace-shell`): click to switch, × to close, + to add from the instrument search.
import { isFutures, pairLabel } from "./feed.ts";
import type { ReactNode } from "react";
import { useI18n } from "./i18n.tsx";

export function PairTabs({ tabs, active, onSelect, onClose, adder }: { tabs: string[]; active: string; onSelect: (p: string) => void; onClose: (p: string) => void; adder: ReactNode }) {
  const { t } = useI18n();
  return (
    <nav className="pairtabs" aria-label={t("tabs.label")}>
      <div role="tablist" className="pairtabs-list">
        {tabs.map((p) => {
          const [b, q] = isFutures(p) ? pairLabel(p).split(" ") : p.split("-");
          return (
            <div key={p} className={`pairtab ${p === active ? "on" : ""}`}>
              <button type="button" role="tab" aria-selected={p === active} className="pairtab-name" onClick={() => onSelect(p)}
                onAuxClick={(e) => { if (e.button === 1 && tabs.length > 1) onClose(p); }}>
                {b}<span className="muted">{isFutures(p) ? ` ${q}` : `-${q}`}</span>
              </button>
              {tabs.length > 1 && <button type="button" className="pairtab-x" aria-label={t("tabs.close", { pair: p })} title={t("tabs.close", { pair: p })} onClick={() => onClose(p)}>×</button>}
            </div>
          );
        })}
      </div>
      {adder}
    </nav>
  );
}
