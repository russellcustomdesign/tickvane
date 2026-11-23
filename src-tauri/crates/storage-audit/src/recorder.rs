//! Market recording (block `stream-capture`, first step): public trades appended to one CSV file per pair and
//! UTC day: `<dir>/<PAIR>/<YYYY-MM-DD>.csv`, header `ts_ms,trade_id,price,size,side`. std-only.
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

pub const HEADER: &str = "ts_ms,trade_id,price,size,side";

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

pub struct TradeRecorder {
    dir: PathBuf,
    open: HashMap<String, (Day, BufWriter<File>)>,
}

impl TradeRecorder {
    pub fn new(dir: impl Into<PathBuf>) -> TradeRecorder { TradeRecorder { dir: dir.into(), open: HashMap::new() } }
    pub fn dir(&self) -> &Path { &self.dir }

    /// Append one trade. `side`: "buy" / "sell" / "" as the venue reported it.
    pub fn write(&mut self, product: &str, ts_ms: i64, trade_id: &str, price: &str, size: &str, side: &str) -> io::Result<()> {
        let p = safe(product).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad pair id"))?;
        let day = utc_date(ts_ms);
        let reopen = self.open.get(p).map(|(d, _)| *d != day).unwrap_or(true);
        if reopen {
            if let Some((_, mut w)) = self.open.remove(p) { w.flush()?; }
            let dir = self.dir.join(p);
            fs::create_dir_all(&dir)?;
            let path = dir.join(format!("{:04}-{:02}-{:02}.csv", day.0, day.1, day.2));
            let new = !path.exists();
            let mut w = BufWriter::new(OpenOptions::new().create(true).append(true).open(&path)?);
            if new { writeln!(w, "{HEADER}")?; }
            self.open.insert(p.to_string(), (day, w));
        }
        let id: String = trade_id.chars().filter(|c| *c != ',' && *c != '\n').collect();
        let w = &mut self.open.get_mut(p).expect("opened above").1;
        writeln!(w, "{ts_ms},{id},{price},{size},{side}")
    }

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
