// Settings file backend (block `settings`): %APPDATA%\Tickvane\settings.json on Windows.
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use storage_audit::SettingsFile;
use tauri::AppHandle;

// Each venue's window keeps its own settings in its data folder (owner 2026-11-30: venues as independent modules);
// language and theme it has not set yet come from the platform's (or Coinbase's) settings.
fn file(app: &AppHandle) -> Result<SettingsFile, String> {
    let base: PathBuf = crate::venue::dir_res(app)?; // Windows: %APPDATA%\Tickvane[\venues\<id> | \lobby]
    Ok(SettingsFile::new(base))
}

/// Settings keys a new venue window takes over from the others.
const INHERIT: &[&str] = &["app.locale", "app.theme", "app.timeZone"];

#[tauri::command]
pub fn settings_read(app: AppHandle) -> Result<Option<String>, String> {
    let own = file(&app)?.read().map_err(|e| e.to_string())?;
    let Some(root) = crate::venue::root(&app) else { return Ok(own) };
    let others: Vec<strategy_core::json::Json> = [root.join("lobby"), root.clone()].into_iter()
        .filter(|d| Some(d) != crate::venue::dir(&app).as_ref())
        .filter_map(|d| SettingsFile::new(d).read().ok().flatten()).filter_map(|t| strategy_core::json::parse(&t).ok()).collect();
    Ok(inherit(own, &others))
}

/// Fill the INHERIT keys a settings text lacks from the first of `others` that has them.
fn inherit(own: Option<String>, others: &[strategy_core::json::Json]) -> Option<String> {
    use strategy_core::json::Json;
    let found: Vec<(&str, Json)> = INHERIT.iter().filter_map(|k| others.iter().find_map(|o| o.get("values").and_then(|v| v.get(k)).cloned()).map(|v| (*k, v))).collect();
    if found.is_empty() { return own; }
    let mut j = match own.as_deref().map(strategy_core::json::parse) {
        Some(Ok(j)) => j,
        Some(Err(_)) => return own,
        None => Json::Obj(Default::default()),
    };
    let Json::Obj(top) = &mut j else { return own };
    let vals = top.entry("values".to_string()).or_insert_with(|| Json::Obj(Default::default()));
    let Json::Obj(vals) = vals else { return own };
    let mut changed = false;
    for (k, v) in found { if !vals.contains_key(k) { vals.insert(k.to_string(), v); changed = true; } }
    if !changed { return own; }
    if !top.contains_key("format") { top.insert("format".into(), Json::Str("ctt-settings".into())); }
    Some(strategy_core::json::to_string(&j))
}

#[tauri::command]
pub fn settings_write(app: AppHandle, text: String) -> Result<(), String> {
    file(&app)?.write(&text).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn settings_backup(app: AppHandle, text: String) -> Result<(), String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    file(&app)?.backup(&text, stamp).map(|_| ()).map_err(|e| e.to_string())
}

/// Folder shown in diagnostics / support.
#[tauri::command]
pub fn settings_dir(app: AppHandle) -> Result<String, String> {
    Ok(file(&app)?.dir().display().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_new_venue_takes_the_language_and_theme() {
        let lobby = strategy_core::json::parse(r#"{"format":"ctt-settings","values":{"app.locale":"ru-RU","app.theme":"dark","ui.x":1}}"#).unwrap();
        let out = super::inherit(None, std::slice::from_ref(&lobby)).unwrap();
        let j = strategy_core::json::parse(&out).unwrap();
        let v = j.get("values").unwrap();
        assert_eq!(v.str("app.locale"), Some("ru-RU"));
        assert!(v.get("ui.x").is_none(), "only language, theme, time zone");
        // its own choice stays
        let own = r#"{"format":"ctt-settings","values":{"app.locale":"en-US","app.theme":"dark","app.timeZone":"UTC"}}"#.to_string();
        assert_eq!(super::inherit(Some(own.clone()), &[lobby]), Some(own));
    }
}
