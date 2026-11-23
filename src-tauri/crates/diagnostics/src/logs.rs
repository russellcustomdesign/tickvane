//! Rotating structured log files and the diagnostics export (master §10.5).
//! Every line is redacted before it reaches disk.

use crate::clock::ClockHealth;
use crate::metrics::Metrics;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use storage_audit::redact;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level { Debug, Info, Warn, Error }

pub struct RotatingLog {
    dir: PathBuf,
    name: String,
    max_bytes: u64,
    keep: usize,
}

impl RotatingLog {
    /// Files: `<name>.log` (current), `<name>.1.log` … `<name>.<keep>.log` (older).
    pub fn new(dir: impl AsRef<Path>, name: &str, max_bytes: u64, keep: usize) -> std::io::Result<RotatingLog> {
        fs::create_dir_all(dir.as_ref())?;
        Ok(RotatingLog { dir: dir.as_ref().to_path_buf(), name: name.to_string(), max_bytes, keep: keep.max(1) })
    }

    fn path(&self, i: usize) -> PathBuf {
        if i == 0 { self.dir.join(format!("{}.log", self.name)) } else { self.dir.join(format!("{}.{}.log", self.name, i)) }
    }

    pub fn write(&self, ts_ms: i64, level: Level, block: &str, message: &str) -> std::io::Result<()> {
        let line = format!("{ts_ms} {level:?} [{block}] {}\n", redact(message).replace('\n', "\\n"));
        let cur = self.path(0);
        if fs::metadata(&cur).map(|m| m.len() + line.len() as u64 > self.max_bytes).unwrap_or(false) {
            self.rotate()?;
        }
        let mut f = OpenOptions::new().create(true).append(true).open(&cur)?;
        f.write_all(line.as_bytes())
    }

    fn rotate(&self) -> std::io::Result<()> {
        let _ = fs::remove_file(self.path(self.keep));
        for i in (0..self.keep).rev() {
            let from = self.path(i);
            if from.exists() { fs::rename(&from, self.path(i + 1))?; }
        }
        Ok(())
    }

    /// Newest last. At most `max_lines` lines across current and rotated files.
    pub fn tail(&self, max_lines: usize) -> Vec<String> {
        let mut all = vec![];
        for i in (0..=self.keep).rev() {
            if let Ok(t) = fs::read_to_string(self.path(i)) { all.extend(t.lines().map(str::to_string)); }
        }
        let start = all.len().saturating_sub(max_lines);
        all.split_off(start)
    }

    pub fn files(&self) -> Vec<PathBuf> { (0..=self.keep).map(|i| self.path(i)).filter(|p| p.exists()).collect() }
}

/// Writes a single text bundle for support. Contains no secrets: everything passes through `redact` again.
/// (A .zip wrapper is added with the shell; the content and redaction rules are defined here.)
pub fn export_diagnostics(out_dir: impl AsRef<Path>, ts_ms: i64, app_version: &str, clock: &ClockHealth, metrics: &Metrics, log: &RotatingLog) -> std::io::Result<PathBuf> {
    fs::create_dir_all(out_dir.as_ref())?;
    let path = out_dir.as_ref().join(format!("diagnostics-{ts_ms}.txt"));
    let mut body = String::new();
    body.push_str(&format!("# Crypto Terminal diagnostics\napp_version: {app_version}\ncreated_ms: {ts_ms}\nos: {} {}\n\n", std::env::consts::OS, std::env::consts::ARCH));
    body.push_str(&format!("## Clock\nstatus: {:?}\noffset_ms: {}\nuncertainty_ms: {}\nsamples: {}\n\n", clock.status, clock.offset_ms, clock.uncertainty_ms, clock.samples));
    body.push_str("## Metrics\n");
    body.push_str(&metrics.summary());
    body.push_str("\n## Recent log (last 500 lines)\n");
    for l in log.tail(500) { body.push_str(&l); body.push('\n'); }
    fs::write(&path, redact(&body))?;
    Ok(path)
}
