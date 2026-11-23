// Settings file backend (block `settings`): %APPDATA%\Tickvane\settings.json on Windows.
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use storage_audit::SettingsFile;
use tauri::{AppHandle, Manager};

fn file(app: &AppHandle) -> Result<SettingsFile, String> {
    let base: PathBuf = app.path().config_dir().map_err(|e| e.to_string())?; // Windows: %APPDATA% (Roaming)
    Ok(SettingsFile::new(base.join("Tickvane")))
}

#[tauri::command]
pub fn settings_read(app: AppHandle) -> Result<Option<String>, String> {
    file(&app)?.read().map_err(|e| e.to_string())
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
