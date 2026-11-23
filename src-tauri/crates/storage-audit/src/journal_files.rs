//! Journal files (block `activity-log`): append rows to CSV files with a header, replace a file atomically.
//! The rows themselves come from `execution_engine::journal`. std-only.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct JournalFiles { dir: PathBuf }

fn safe(name: &str) -> bool {
    !name.is_empty() && !name.contains("..") && name.split('/').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
}

impl JournalFiles {
    pub fn new(dir: impl Into<PathBuf>) -> JournalFiles { JournalFiles { dir: dir.into() } }
    pub fn dir(&self) -> &Path { &self.dir }

    /// Append `rows` to `<dir>/<name>`; a new file starts with `header`.
    pub fn append(&self, name: &str, header: &str, rows: &[String]) -> io::Result<()> {
        if rows.is_empty() { return Ok(()); }
        if !safe(name) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad journal file name")); }
        let path = self.dir.join(name);
        if let Some(p) = path.parent() { fs::create_dir_all(p)?; }
        let new = !path.exists();
        let mut text = String::new();
        if new { text.push_str(header); text.push('\n'); }
        for r in rows { text.push_str(r); text.push('\n'); }
        OpenOptions::new().create(true).append(true).open(&path)?.write_all(text.as_bytes())
    }

    /// Replace `<dir>/<name>` with `content` (write to a temp file, then rename).
    pub fn replace(&self, name: &str, content: &str) -> io::Result<()> {
        if !safe(name) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad journal file name")); }
        let path = self.dir.join(name);
        if let Some(p) = path.parent() { fs::create_dir_all(p)?; }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, content)?;
        fs::rename(&tmp, &path)
    }

    pub fn size_on_disk(&self) -> u64 {
        fn walk(p: &Path) -> u64 {
            fs::read_dir(p).map(|rd| rd.filter_map(|e| e.ok()).map(|e| {
                let path = e.path();
                if path.is_dir() { walk(&path) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }
            }).sum()).unwrap_or(0)
        }
        walk(&self.dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appends_with_one_header_and_replaces() {
        let dir = std::env::temp_dir().join(format!("tickvane-journal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let j = JournalFiles::new(&dir);
        j.append("events/2026-11-22.csv", "a,b", &["1,2".into()]).unwrap();
        j.append("events/2026-11-22.csv", "a,b", &["3,4".into()]).unwrap();
        j.append("events/2026-11-22.csv", "a,b", &[]).unwrap();
        assert_eq!(fs::read_to_string(dir.join("events/2026-11-22.csv")).unwrap(), "a,b\n1,2\n3,4\n");
        j.replace("positions-open.csv", "h\n").unwrap();
        j.replace("positions-open.csv", "h\nx\n").unwrap();
        assert_eq!(fs::read_to_string(dir.join("positions-open.csv")).unwrap(), "h\nx\n");
        assert!(j.append("../x.csv", "h", &["1".into()]).is_err());
        assert!(j.size_on_disk() > 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
