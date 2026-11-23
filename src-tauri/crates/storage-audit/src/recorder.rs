//! Market recording (block `stream-capture`): per pair and UTC day
//! - `<dir>/<PAIR>/<YYYY-MM-DD>.csv` — public trades, header `ts_ms,trade_id,price,size,side`;
//! - `<dir>/<PAIR>/<YYYY-MM-DD>.book.csv` — order book, header `ts_ms,kind,side,price,size`: kind `S` rows with
//!   one time stamp are a full snapshot (they replace the book), kind `U` rows change one level (size 0 removes it).
//!
//! std-only.
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

pub const HEADER: &str = "ts_ms,trade_id,price,size,side";
pub const BOOK_HEADER: &str = "ts_ms,kind,side,price,size";

/// Civil date (UTC) of a Unix time in ms: (year, month, day).
pub fn utc_date(ms: i64) -> Day {
    // Howard Hinnant's days-from-civil inverse
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn safe(product: &str) -> Option<&str> {
    if !product.is_empty() && product.len() <= 30 && product.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { Some(product) } else { None }
}

/// (year, month, day) in UTC.
pub type Day = (i64, u32, u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedDay { pub product: String, pub day: String, pub trade_bytes: u64, pub book_bytes: u64 }

pub struct TradeRecorder {
    dir: PathBuf,
    open: HashMap<String, (Day, BufWriter<File>)>,
}

impl TradeRecorder {
    pub fn new(dir: impl Into<PathBuf>) -> TradeRecorder { TradeRecorder { dir: dir.into(), open: HashMap::new() } }
    pub fn dir(&self) -> &Path { &self.dir }

    fn writer(&mut self, product: &str, ts_ms: i64, book: bool) -> io::Result<&mut BufWriter<File>> {
        let p = safe(product).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad pair id"))?;
        let key = if book { format!("{p}#book") } else { p.to_string() };
        let day = utc_date(ts_ms);
        let reopen = self.open.get(&key).map(|(d, _)| *d != day).unwrap_or(true);
        if reopen {
            if let Some((_, mut w)) = self.open.remove(&key) { w.flush()?; }
            let dir = self.dir.join(p);
            fs::create_dir_all(&dir)?;
            let path = dir.join(format!("{:04}-{:02}-{:02}{}.csv", day.0, day.1, day.2, if book { ".book" } else { "" }));
            let new = !path.exists();
            let mut w = BufWriter::new(OpenOptions::new().create(true).append(true).open(&path)?);
            if new { writeln!(w, "{}", if book { BOOK_HEADER } else { HEADER })?; }
            self.open.insert(key.clone(), (day, w));
        }
        Ok(&mut self.open.get_mut(&key).expect("opened above").1)
    }

    /// Append one trade. `side`: "buy" / "sell" / "" as the venue reported it.
    pub fn write(&mut self, product: &str, ts_ms: i64, trade_id: &str, price: &str, size: &str, side: &str) -> io::Result<()> {
        let id: String = trade_id.chars().filter(|c| *c != ',' && *c != '\n').collect();
        let w = self.writer(product, ts_ms, false)?;
        writeln!(w, "{ts_ms},{id},{price},{size},{side}")
    }

    /// Append order book rows (`kind,side,price,size` without the time; see the module doc).
    pub fn write_book(&mut self, product: &str, ts_ms: i64, rows: &[String]) -> io::Result<()> {
        if rows.is_empty() { return Ok(()); }
        let w = self.writer(product, ts_ms, true)?;
        for r in rows { writeln!(w, "{ts_ms},{r}")?; }
        Ok(())
    }

    /// Delete recorded days older than `keep_days` (counted from the UTC day of `now_ms`). 0 = keep all.
    pub fn prune(&mut self, keep_days: u32, now_ms: i64) -> io::Result<usize> {
        if keep_days == 0 { return Ok(0); }
        let cutoff = utc_date(now_ms - keep_days as i64 * 86_400_000);
        let cut = format!("{:04}-{:02}-{:02}", cutoff.0, cutoff.1, cutoff.2);
        let mut n = 0;
        for d in self.days() {
            if d.day.as_str() < cut.as_str() {
                self.open.retain(|k, _| k != &d.product && k != &format!("{}#book", d.product));
                for f in [format!("{}.csv", d.day), format!("{}.book.csv", d.day)] {
                    let path = self.dir.join(&d.product).join(f);
                    if path.exists() { fs::remove_file(path)?; n += 1; }
                }
            }
        }
        Ok(n)
    }

    /// Recorded days, newest first.
    pub fn days(&self) -> Vec<RecordedDay> {
        let mut out = vec![];
        let Ok(pairs) = fs::read_dir(&self.dir) else { return out };
        for pe in pairs.filter_map(|e| e.ok()) {
            let product = pe.file_name().to_string_lossy().into_owned();
            if safe(&product).is_none() || !pe.path().is_dir() { continue; }
            let Ok(files) = fs::read_dir(pe.path()) else { continue };
            let mut by_day: HashMap<String, (u64, u64)> = HashMap::new();
            for fe in files.filter_map(|e| e.ok()) {
                let name = fe.file_name().to_string_lossy().into_owned();
                let len = fe.metadata().map(|m| m.len()).unwrap_or(0);
                if let Some(day) = name.strip_suffix(".book.csv") { by_day.entry(day.to_string()).or_default().1 += len; }
                else if let Some(day) = name.strip_suffix(".csv") { by_day.entry(day.to_string()).or_default().0 += len; }
            }
            for (day, (t, b)) in by_day {
                if day.len() == 10 && day.as_bytes()[4] == b'-' { out.push(RecordedDay { product: product.clone(), day, trade_bytes: t, book_bytes: b }); }
            }
        }
        out.sort_by(|a, b| b.day.cmp(&a.day).then(a.product.cmp(&b.product)));
        out
    }

    /// Close every open file (before deleting recordings); the next write opens them again.
    pub fn close_all(&mut self) { for (_, mut w) in self.open.drain().map(|(_, v)| v) { let _ = w.flush(); } }

    pub fn flush(&mut self) -> io::Result<()> { for (_, w) in self.open.values_mut() { w.flush()?; } Ok(()) }

    /// Total bytes recorded on disk.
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
