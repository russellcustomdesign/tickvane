// Notifications (owner 2026-11-25 «чтобы это мгновенно мне пришло»): a signal of a filter alert or a signal strategy
// goes, besides «Алерты», to a Windows notification with sound (shown even when the window is hidden or minimized)
// and, when the owner turns it on, to Telegram (own bot: the token lives in the Windows credential store, the chat
// id in Tickvane\notify.json). The same pair and source notify at most once per `cooldown_s`.
// Also here: whether closing the window hides Tickvane in the tray (it keeps watching the market).
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::json::{self, esc};
use tauri::{AppHandle, Manager, State};

const KEYRING_SERVICE: &str = "Tickvane";
const KEYRING_USER: &str = "telegram-bot-token";

#[derive(Debug, Clone, PartialEq)]
pub struct Cfg { pub toast: bool, pub telegram: bool, pub chat_id: String, pub cooldown_s: u32, pub tray_close: bool }
impl Default for Cfg { fn default() -> Self { Cfg { toast: true, telegram: false, chat_id: String::new(), cooldown_s: 300, tray_close: true } } }
impl Cfg {
    fn parse(t: &str) -> Cfg {
        let d = Cfg::default();
        let Ok(j) = json::parse(t) else { return d };
        Cfg {
            toast: j.bool("toast").unwrap_or(d.toast), telegram: j.bool("telegram").unwrap_or(d.telegram),
            chat_id: j.str("chat_id").unwrap_or("").trim().chars().filter(|c| c.is_ascii_digit() || *c == '-' || *c == '@' || c.is_ascii_alphanumeric() || *c == '_').take(64).collect(),
            cooldown_s: j.num("cooldown_s").map(|x| x.clamp(0.0, 86_400.0) as u32).unwrap_or(d.cooldown_s),
            tray_close: j.bool("tray_close").unwrap_or(d.tray_close),
        }
    }
    fn to_json(&self) -> String {
        format!("{{\"toast\":{},\"telegram\":{},\"chat_id\":{},\"cooldown_s\":{},\"tray_close\":{}}}", self.toast, self.telegram, esc(&self.chat_id), self.cooldown_s, self.tray_close)
    }
}

#[derive(Default)]
pub struct NotifyState { inner: Mutex<Inner> }
#[derive(Default)]
struct Inner { cfg: Option<Cfg>, last: BTreeMap<String, i64>, sent: u32, failed: String }

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }
fn path(app: &AppHandle) -> Option<std::path::PathBuf> { crate::venue::root(app).map(|d| d.join("notify.json")) }
fn token() -> Option<String> { keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).ok()?.get_password().ok().filter(|k| !k.is_empty()) }

/// The settings (read once from disk).
pub fn cfg(app: &AppHandle) -> Cfg {
    let Some(st) = app.try_state::<NotifyState>() else { return Cfg::default() };
    let Ok(mut g) = st.inner.lock() else { return Cfg::default() };
    if g.cfg.is_none() { g.cfg = Some(path(app).and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Cfg::parse(&t)).unwrap_or_default()); }
    g.cfg.clone().unwrap_or_default()
}

fn state_json(app: &AppHandle) -> String {
    let c = cfg(app);
    let (sent, failed) = app.try_state::<NotifyState>().and_then(|st| st.inner.lock().ok().map(|g| (g.sent, g.failed.clone()))).unwrap_or_default();
    format!("{{\"config\":{},\"has_token\":{},\"sent\":{},\"failed\":{}}}", c.to_json(), token().is_some(), sent, esc(&failed))
}

#[tauri::command]
pub fn notify_get(app: AppHandle) -> String { state_json(&app) }

/// Save the settings; `token`: a new Telegram bot token (empty = remove), None = keep.
#[tauri::command]
pub fn notify_set(app: AppHandle, st: State<'_, NotifyState>, config: String, token: Option<String>) -> Result<String, String> {
    let c = Cfg::parse(&config);
    if let Some(t) = token {
        let e = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
        let t = t.trim();
        if t.is_empty() { let _ = e.delete_credential(); } else {
            if !t.contains(':') || t.len() > 100 { return Err("telegram token looks wrong (it is like 123456:ABC…)".into()); }
            e.set_password(t).map_err(|e| e.to_string())?;
        }
    }
    if let Some(p) = path(&app) {
        if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
        std::fs::write(&p, c.to_json()).map_err(|e| e.to_string())?;
    }
    if let Ok(mut g) = st.inner.lock() { g.cfg = Some(c); }
    Ok(state_json(&app))
}

/// A test notification on every channel that is on (no cooldown). Returns what happened per channel.
#[tauri::command]
pub async fn notify_test(app: AppHandle) -> Result<String, String> {
    let c = cfg(&app);
    let mut out = vec![];
    if c.toast { out.push(format!("toast: {}", toast("Tickvane", "Проверка уведомлений / notification test").map(|_| "ok".to_string()).unwrap_or_else(|e| e))); }
    if c.telegram { out.push(format!("telegram: {}", telegram(&c, "Tickvane: проверка уведомлений / notification test").await.map(|_| "ok".to_string()).unwrap_or_else(|e| e))); }
    if out.is_empty() { return Err("no channel is on".into()); }
    Ok(out.join(" · "))
}

/// Send a signal (filter alert, signal strategy): `key` = source + pair for the cooldown.
pub fn send(app: &AppHandle, key: &str, title: &str, body: &str) {
    let c = cfg(app);
    if !c.toast && !c.telegram { return; }
    let now = now_ms();
    if let Some(st) = app.try_state::<NotifyState>() {
        let Ok(mut g) = st.inner.lock() else { return };
        if let Some(t) = g.last.get(key) { if now - t < c.cooldown_s as i64 * 1000 { return; } }
        g.last.insert(key.to_string(), now);
        g.last.retain(|_, t| now - *t < 86_400_000);
    }
    // which exchange window sent it (owner 2026-12-05): «[Kraken Pro] …», «[Coinbase Advanced] …»
    let title = match crate::venue::id() { Some(_) => format!("[{}] {title}", crate::venue::name()), None => title.to_string() };
    let (app2, body) = (app.clone(), body.to_string());
    tauri::async_runtime::spawn(async move {
        let mut err = String::new();
        if c.toast { if let Err(e) = toast(&title, &body) { err = format!("toast: {e}"); } }
        if c.telegram { if let Err(e) = telegram(&c, &format!("{title}\n{body}")).await { err = format!("telegram: {e}"); } }
        if let Some(st) = app2.try_state::<NotifyState>() { if let Ok(mut g) = st.inner.lock() { g.sent += 1; if !err.is_empty() { g.failed = err; } } }
    });
}

/// Once per run: tell the owner the window went to the tray (closing hides it there).
pub fn hidden(app: &AppHandle) {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    let _ = app;
    let _ = toast("Tickvane", "Работает в трее (значок у часов) и продолжает следить за рынком. Выход — правый клик по значку → «Выход».");
}

/// A Windows notification (toast, with the system sound) through PowerShell's WinRT access — no extra package.
#[cfg(windows)]
fn toast(title: &str, body: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;");
    let xml = format!("<toast><visual><binding template='ToastGeneric'><text>{}</text><text>{}</text></binding></visual><audio src='ms-winsoundevent:Notification.Default'/></toast>", x(title), x(body));
    // PowerShell's own app id is registered on every Windows 10 / 11, so the toast shows without an installer entry
    let script = format!(
        "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null; \
         [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] > $null; \
         $d = New-Object Windows.Data.Xml.Dom.XmlDocument; $d.LoadXml('{}'); \
         $t = [Windows.UI.Notifications.ToastNotification]::new($d); \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($t)",
        xml.replace('\'', "''"));
    std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(|e| e.to_string())
}
#[cfg(not(windows))]
fn toast(_title: &str, _body: &str) -> Result<(), String> { Err("Windows only".into()) }

async fn telegram(c: &Cfg, text: &str) -> Result<(), String> {
    let t = token().ok_or("no bot token")?;
    if c.chat_id.is_empty() { return Err("no chat id".into()); }
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let body = format!("{{\"chat_id\":{},\"text\":{},\"disable_web_page_preview\":true}}", esc(&c.chat_id), esc(text));
    let r = client.post(format!("https://api.telegram.org/bot{t}/sendMessage")).header("content-type", "application/json").body(body).send().await.map_err(|e| format!("network: {}", e.without_url()))?;
    let status = r.status().as_u16();
    let txt = r.text().await.unwrap_or_default();
    if status == 200 { Ok(()) } else { Err(format!("{status} {}", json::parse(&txt).ok().and_then(|j| j.str("description").map(str::to_string)).unwrap_or_else(|| txt.chars().take(120).collect()))) }
}
