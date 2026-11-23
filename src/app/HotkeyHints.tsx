// Overlay listing the chart-trading hotkeys (toggle with the "hints" hotkey or the toolbar button).
import { useI18n } from "./i18n.tsx";
import { ACTIONS, bindingLabel, type Bindings } from "./hotkeys.ts";

export function HotkeyHints({ bindings, onClose }: { bindings: Bindings; onClose: () => void }) {
  const { t } = useI18n();
  const words = { click: t("hotkeys.mouse.click"), dblclick: t("hotkeys.mouse.dblclick"), rightclick: t("hotkeys.mouse.rightclick") };
  return (
    <div className="hints" role="dialog" aria-label={t("hotkeys.title")} onClick={onClose}>
      <table>
        <tbody>{ACTIONS.map((a) => <tr key={a}><td>{t(`hotkeys.action.${a}`)}</td><td className="r">{bindingLabel(bindings[a], words)}</td></tr>)}</tbody>
      </table>
    </div>
  );
}
