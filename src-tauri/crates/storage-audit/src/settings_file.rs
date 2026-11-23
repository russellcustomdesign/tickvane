//! Settings file on disk (block `settings`, file backend). std-only.
//! `settings.json` is replaced atomically (write a temp file, then rename), so a crash never leaves half a file.
//! Unreadable files are copied to `backups/` before they are replaced; only the newest `KEEP_BACKUPS` copies stay.
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "settings.json";
pub const MAX_BYTES: usize = 1 << 20;
pub const KEEP_BACKUPS: usize = 5;

#[derive(Debug, Clone)]
pub struct SettingsFile { dir: PathBuf }

impl SettingsFile {
    pub fn new(dir: impl Into<PathBuf>) -> Self { SettingsFile { dir: dir.into() } }
    pub fn path(&self) -> PathBuf { self.dir.join(FILE_NAME) }
    pub fn dir(&self) -> &Path { &self.dir }

    /// `Ok(None)` when there is no file yet.
    pub fn read(&self) -> io::Result<Option<String>> {
        match fs::read(self.path()) {
            Ok(bytes) if bytes.len() > MAX_BYTES => Err(io::Error::new(io::ErrorKind::InvalidData, "settings file too large")),
            Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "settings file is not UTF-8")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn write(&self, text: &str) -> io::Result<()> {
        if text.len() > MAX_BYTES { return Err(io::Error::new(io::ErrorKind::InvalidInput, "settings too large")); }
        fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("{FILE_NAME}.tmp"));
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        // std::fs::rename replaces an existing file on Windows (MoveFileEx with REPLACE_EXISTING) and Unix.
        fs::rename(&tmp, self.path())
    }

    /// Keep a copy as `backups/settings-<stamp>.json`; `stamp` is chosen by the caller (e.g. Unix ms).
    pub fn backup(&self, text: &str, stamp: u64) -> io::Result<PathBuf> {
        if text.len() > MAX_BYTES { return Err(io::Error::new(io::ErrorKind::InvalidInput, "backup too large")); }
        let dir = self.dir.join("backups");
        fs::create_dir_all(&dir)?;
        let p = dir.join(format!("settings-{stamp:013}.json"));
        fs::write(&p, text)?;
        let mut old: Vec<PathBuf> = fs::read_dir(&dir)?.filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("settings-") && n.ends_with(".json")).unwrap_or(false))
            .collect();
        old.sort();
        let extra = old.len().saturating_sub(KEEP_BACKUPS);
        for p in old.into_iter().take(extra) { let _ = fs::remove_file(p); }
        Ok(p)
    }
}
