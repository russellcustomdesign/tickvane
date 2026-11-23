//! Disk usage and cleanup of the app's own folders (Settings → Storage). Best effort: a file that is in use
//! (e.g. the browser cache while the window is open) is skipped and counted, never forced. std-only.
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// (bytes, files) under `p`, recursively; 0 for a missing folder.
pub fn dir_size(p: &Path) -> (u64, u64) {
    let Ok(rd) = fs::read_dir(p) else { return (0, 0) };
    let mut out = (0, 0);
    for e in rd.filter_map(|e| e.ok()) {
        let path = e.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_dir() { let (b, f) = dir_size(&path); out.0 += b; out.1 += f; } else { out.0 += meta.len(); out.1 += 1; }
    }
    out
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cleaned { pub freed: u64, pub removed: u64, pub skipped: u64 }

/// Delete files under `p` (the folder itself stays). `older_than`: only files last modified before that age.
/// Empty sub-folders are removed. Symlinks are deleted as links, never followed.
pub fn clear_dir(p: &Path, older_than: Option<Duration>) -> Cleaned {
    let mut c = Cleaned::default();
    let cutoff = older_than.and_then(|d| SystemTime::now().checked_sub(d));
    clear(p, cutoff, &mut c);
    c
}

fn clear(p: &Path, cutoff: Option<SystemTime>, c: &mut Cleaned) {
    let Ok(rd) = fs::read_dir(p) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let path = e.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_dir() {
            clear(&path, cutoff, c);
            let _ = fs::remove_dir(&path); // only succeeds when empty
            continue;
        }
        if let (Some(cut), Ok(m)) = (cutoff, meta.modified()) { if m >= cut { continue; } }
        match fs::remove_file(&path) { Ok(()) => { c.freed += meta.len(); c.removed += 1; } Err(_) => c.skipped += 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes_and_clears_files_but_keeps_the_folder() {
        let dir = std::env::temp_dir().join(format!("tickvane-disk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("x.bin"), [0u8; 100]).unwrap();
        fs::write(dir.join("a/b/y.bin"), [0u8; 50]).unwrap();
        assert_eq!(dir_size(&dir), (150, 2));
        assert_eq!(clear_dir(&dir, Some(Duration::from_secs(3600))), Cleaned::default(), "nothing is an hour old yet");
        assert_eq!(clear_dir(&dir, None), Cleaned { freed: 150, removed: 2, skipped: 0 });
        assert!(dir.exists() && !dir.join("a").exists());
        assert_eq!(dir_size(&dir.join("missing")), (0, 0));
        let _ = fs::remove_dir_all(&dir);
    }
}
