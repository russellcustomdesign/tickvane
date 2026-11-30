// Venues as independent modules (owner 2026-11-30: «каждое окно биржи может быть независимым … модуль коинбейс
// независимо живет от целой платформы»). Tickvane started without arguments is the platform: the venue choice
// (lobby). «Открыть» starts the same program again with `--venue <id>` as a process of its own, in its own Windows
// window: its market data, demo account, strategies, limits, reports and settings live in its own data folder, and one
// venue stopping or crashing does not touch the others. Data folders under %APPDATA%\Tickvane:
//   coinbase        — the folder itself (where everything was before, so nothing moves);
//   other venues    — venues\<id>\;
//   the platform    — lobby\ (its own settings: language, theme).
// Shared by all: ai.json / ai-usage.json (the owner's AI and its spend) and notify.json (where notices go).
use std::path::PathBuf;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

static VENUE: OnceLock<Option<String>> = OnceLock::new();
/// The open lock of this venue's data folder, held for the life of the process (another start of the same venue sees it).
static LOCK: OnceLock<std::fs::File> = OnceLock::new();

/// Venues this build can open.
pub const KNOWN: &[(&str, &str)] = &[("coinbase", "Coinbase Advanced"), ("kraken", "Kraken Pro")];

fn valid(id: &str) -> bool { KNOWN.iter().any(|(k, _)| *k == id) }

/// Read `--venue <id>` from the command line once, at start.
pub fn init_from_args() {
    let args: Vec<String> = std::env::args().collect();
    let v = args.iter().position(|a| a == "--venue").and_then(|i| args.get(i + 1)).filter(|v| valid(v)).cloned();
    let _ = VENUE.set(v);
}

/// This process's venue; None = the platform (venue choice).
pub fn id() -> Option<&'static str> { VENUE.get().and_then(|v| v.as_deref()) }
pub fn name() -> &'static str { id().and_then(|v| KNOWN.iter().find(|(k, _)| *k == v)).map(|x| x.1).unwrap_or("Tickvane") }

/// %APPDATA%\Tickvane — shared by all venues.
pub fn root(app: &AppHandle) -> Option<PathBuf> {
    let d = app.path().config_dir().ok()?.join("Tickvane");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn dir_of(root: PathBuf, venue: Option<&str>) -> PathBuf {
    match venue {
        Some("coinbase") => root,
        Some(v) => root.join("venues").join(v),
        None => root.join("lobby"),
    }
}

/// This venue's data folder (created).
pub fn dir(app: &AppHandle) -> Option<PathBuf> {
    let d = dir_of(root(app)?, id());
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// Same as `dir`, as an error string for commands.
pub fn dir_res(app: &AppHandle) -> Result<PathBuf, String> { dir(app).ok_or_else(|| "no data folder".to_string()) }

#[cfg(windows)]
fn open_locked(p: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // share mode 0: nobody else may open the file while this process holds it
    std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(p)
}
#[cfg(not(windows))]
fn open_locked(p: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(p)
}

/// The process takes its folder's lock at start (the platform's too: «← Площадки» does not start a second one).
pub fn take_lock(app: &AppHandle) {
    if let Some(d) = dir(app) { if let Ok(f) = open_locked(&d.join("venue.lock")) { let _ = LOCK.set(f); } }
}

/// Is this venue open in another window now?
fn running(app: &AppHandle, venue: &str) -> bool {
    if id() == Some(venue) || (venue == "lobby" && id().is_none()) { return true; }
    let Some(r) = root(app) else { return false };
    let d = dir_of(r, (venue != "lobby").then_some(venue));
    if !d.join("venue.lock").exists() { return false; }
    cfg!(windows) && open_locked(&d.join("venue.lock")).is_err()
}

/// This window's venue ("" = the platform's venue choice) and the venues open now.
#[tauri::command]
pub fn venue_self(app: AppHandle) -> String {
    let open: Vec<String> = KNOWN.iter().filter(|(k, _)| running(&app, k)).map(|(k, _)| strategy_core::json::esc(k)).collect();
    format!("{{\"venue\":{},\"open\":[{}]}}", strategy_core::json::esc(id().unwrap_or("")), open.join(","))
}

/// Open a venue in a window of its own (a new process), or the platform's window ("lobby"). "opened", or
/// "already_open" when it is open now.
#[tauri::command]
pub fn venue_open(app: AppHandle, venue: String) -> Result<String, String> {
    if !valid(&venue) && venue != "lobby" { return Err("unknown venue".into()); }
    if running(&app, &venue) {
        // it may be hidden in the tray or behind other windows: ask it to come to the front
        if let Some(r) = root(&app) { let _ = std::fs::write(dir_of(r, (venue != "lobby").then_some(venue.as_str())).join(FOCUS), b"1"); }
        return Ok("already_open".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(exe);
    if venue != "lobby" { cmd.arg("--venue").arg(&venue); }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok("opened".into())
}

const FOCUS: &str = "focus.req";

/// Watch this process's «come to the front» requests (another window's «Открыть» for a venue already open — say,
/// hidden in the tray): show, restore and focus the window.
pub async fn watch_focus(app: AppHandle) {
    let Some(p) = dir(&app).map(|d| d.join(FOCUS)) else { return };
    let _ = std::fs::remove_file(&p);
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        if std::fs::remove_file(&p).is_ok() {
            for w in app.webview_windows().values() { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); }
        }
    }
}

/// The window's title: «Tickvane — Coinbase Advanced».
pub fn title() -> String { if id().is_some() { format!("Tickvane — {}", name()) } else { "Tickvane".into() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_per_venue() {
        let r = PathBuf::from("T");
        assert_eq!(dir_of(r.clone(), Some("coinbase")), PathBuf::from("T"));
        assert_eq!(dir_of(r.clone(), Some("kraken")), PathBuf::from("T").join("venues").join("kraken"));
        assert_eq!(dir_of(r, None), PathBuf::from("T").join("lobby"));
    }
}
