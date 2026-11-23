// Settings → Storage (block settings): what Tickvane keeps on disk and cleaning it. Only the app's own folders;
// a file in use is skipped, never forced. The demo account and settings are never deleted here.
use crate::demo::DemoState;
use market_ingestion::wire::esc;
use std::path::PathBuf;
use std::time::Duration;
use storage_audit::disk::{clear_dir, dir_size, Cleaned};
use tauri::{AppHandle, Manager};

/// Browser cache folders of the window (WebView2) that are safe to delete: they are rebuilt on use.
const WEB_CACHE: [&str; 7] = ["Default/Cache", "Default/Code Cache", "Default/GPUCache", "Default/DawnWebGPUCache", "Default/DawnGraphiteCache", "GrShaderCache", "ShaderCache"];

fn root(app: &AppHandle) -> Option<PathBuf> { app.path().config_dir().ok().map(|d| d.join("Tickvane")) }
fn journal_dir(app: &AppHandle) -> Option<PathBuf> {
    let d = app.try_state::<DemoState>()?;
    let out = d.journal.as_ref().map(|j| j.dir().to_path_buf());
    out
}
fn web_dir(app: &AppHandle) -> Option<PathBuf> { app.path().app_local_data_dir().ok().map(|d| d.join("EBWebView")) }

/// [{"id","path","bytes","files"}] for recordings, journal, webview (cache only) and other (account, settings, backups).
#[tauri::command]
pub fn storage_info(app: AppHandle) -> String {
    let rec = crate::record::dir(&app);
    let jou = journal_dir(&app);
    let size = |p: &Option<PathBuf>| p.as_ref().map(|p| dir_size(p)).unwrap_or((0, 0));
    let (rb, rf) = size(&rec);
    let (jb, jf) = size(&jou);
    let web = web_dir(&app);
    let (mut wb, mut wf) = (0, 0);
    if let Some(w) = &web { for c in WEB_CACHE { let (b, f) = dir_size(&w.join(c)); wb += b; wf += f; } }
    let (tb, tf) = size(&root(&app));
    let row = |id: &str, p: &Option<PathBuf>, b: u64, f: u64| format!("{{\"id\":{},\"path\":{},\"bytes\":{},\"files\":{}}}", esc(id), esc(&p.as_ref().map(|p| p.display().to_string()).unwrap_or_default()), b, f);
    let rows = [
        row("recordings", &rec, rb, rf),
        row("journal", &jou, jb, jf),
        row("webview", &web, wb, wf),
        row("other", &root(&app), tb.saturating_sub(rb + jb), tf.saturating_sub(rf + jf)),
    ];
    format!("[{}]", rows.join(","))
}

/// Clean one area: "recordings", "journal" or "webview"; `older_days` = only files older than that many days.
/// Returns {"freed","removed","skipped"}.
#[tauri::command]
pub fn storage_clean(app: AppHandle, what: String, older_days: Option<u32>) -> Result<String, String> {
    let age = older_days.map(|d| Duration::from_secs(d as u64 * 86_400));
    let c = match what.as_str() {
        "recordings" => {
            let dir = crate::record::dir(&app).ok_or_else(|| "no_folder".to_string())?;
            crate::record::close_files(&app);
            clear_dir(&dir, age)
        }
        "journal" => {
            let dir = journal_dir(&app).ok_or_else(|| "no_folder".to_string())?;
            clear_dir(&dir, age)
        }
        "webview" => {
            let dir = web_dir(&app).ok_or_else(|| "no_folder".to_string())?;
            let mut c = Cleaned::default();
            for sub in WEB_CACHE {
                let r = clear_dir(&dir.join(sub), age);
                c.freed += r.freed; c.removed += r.removed; c.skipped += r.skipped;
            }
            c
        }
        _ => return Err("bad_area".to_string()),
    };
    Ok(format!("{{\"freed\":{},\"removed\":{},\"skipped\":{}}}", c.freed, c.removed, c.skipped))
}
