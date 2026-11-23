use storage_audit::settings_file::{SettingsFile, KEEP_BACKUPS, MAX_BYTES};
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tickvane-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn missing_file_reads_as_none_then_round_trips() {
    let f = SettingsFile::new(tmp("rt").join("Tickvane"));
    assert_eq!(f.read().unwrap(), None);
    f.write("{\"a\":1}").unwrap();
    assert_eq!(f.read().unwrap().as_deref(), Some("{\"a\":1}"));
    f.write("{\"a\":2}").unwrap();
    assert_eq!(f.read().unwrap().as_deref(), Some("{\"a\":2}"), "replaces the existing file");
    assert!(!f.dir().join("settings.json.tmp").exists(), "no temp file left behind");
}

#[test]
fn oversized_settings_are_refused() {
    let f = SettingsFile::new(tmp("big"));
    assert!(f.write(&"x".repeat(MAX_BYTES + 1)).is_err());
    assert_eq!(f.read().unwrap(), None);
}

#[test]
fn backups_keep_only_the_newest() {
    let f = SettingsFile::new(tmp("bak"));
    for i in 0..(KEEP_BACKUPS as u64 + 3) { f.backup(&format!("v{i}"), 1_000 + i).unwrap(); }
    let mut names: Vec<String> = std::fs::read_dir(f.dir().join("backups")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names.len(), KEEP_BACKUPS);
    assert_eq!(names[0], "settings-0000000001003.json");
}
