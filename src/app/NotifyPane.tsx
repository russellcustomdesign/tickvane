// Settings → «Уведомления»: Windows notifications with sound, Telegram (own bot), how often the same signal repeats,
// and whether closing the window keeps Tickvane in the tray. The bot token goes to the Windows credential store.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";

interface NotifyCfg { toast: boolean; telegram: boolean; chat_id: string; cooldown_s: number; tray_close: boolean }
interface NotifyState { config: NotifyCfg; has_token: boolean; sent: number; failed: string }

export function NotifyPane() {
  const { t } = useI18n();
  const [st, setSt] = useState<NotifyState | null>(null);
  const [cfg, setCfg] = useState<NotifyCfg | null>(null);
  const [token, setToken] = useState("");
  const [msg, setMsg] = useState("");
  useEffect(() => { invoke<string>("notify_get").then((r) => { const x = JSON.parse(r) as NotifyState; setSt(x); setCfg(x.config); }).catch((e) => setMsg(String(e))); }, []);
  if (!cfg) return <p className="muted">{msg || "…"}</p>;
  const save = () => invoke<string>("notify_set", { config: JSON.stringify(cfg), token: token.trim() ? token.trim() : null })
    .then((r) => { const x = JSON.parse(r) as NotifyState; setSt(x); setCfg(x.config); setToken(""); setMsg(t("notify.saved")); }).catch((e) => setMsg(String(e)));
  return (
    <div className="notify-pane">
      <p className="muted small">{t("notify.help")}</p>
      <label className="check"><input type="checkbox" name="notify-toast" checked={cfg.toast} onChange={(e) => setCfg({ ...cfg, toast: e.target.checked })} /> {t("notify.toast")}</label>
      <label className="check"><input type="checkbox" name="notify-tray" checked={cfg.tray_close} onChange={(e) => setCfg({ ...cfg, tray_close: e.target.checked })} /> {t("notify.tray")}</label>
      <label className="small">{t("notify.cooldown")}<input name="notify-cooldown" inputMode="numeric" value={Math.round(cfg.cooldown_s / 60)} onChange={(e) => setCfg({ ...cfg, cooldown_s: Math.max(0, +e.target.value || 0) * 60 })} /></label>
      <fieldset className="notify-tg">
        <legend><label className="check"><input type="checkbox" name="notify-telegram" checked={cfg.telegram} onChange={(e) => setCfg({ ...cfg, telegram: e.target.checked })} /> Telegram</label></legend>
        <p className="muted small">{t("notify.tg_help")}</p>
        <label className="small">{t("notify.tg_token")}<input name="notify-token" type="password" autoComplete="off" value={token} placeholder={st?.has_token ? t("notify.tg_token_saved") : "123456789:AA…"} onChange={(e) => setToken(e.target.value)} /></label>
        <label className="small">{t("notify.tg_chat")}<input name="notify-chat" value={cfg.chat_id} placeholder="123456789" onChange={(e) => setCfg({ ...cfg, chat_id: e.target.value })} /></label>
      </fieldset>
      <div className="row">
        <button type="button" className="primary small notify-save" onClick={() => void save()}>{t("notify.save")}</button>
        <button type="button" className="ghost small notify-test" onClick={() => { setMsg("…"); invoke<string>("notify_test").then((r) => setMsg(r)).catch((e) => setMsg(String(e))); }}>{t("notify.test")}</button>
        <span className="muted small">{msg}</span>
      </div>
      {st && <p className="muted small">{t("notify.sent", { n: st.sent })}{st.failed ? <span className="down"> · {st.failed}</span> : null}</p>}
    </div>
  );
}
