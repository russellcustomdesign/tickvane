//! Recording and replay of a pair's market (block `stream-capture`).
//!
//! `BookSampler` turns the live book into compact rows for the `.book.csv` file: the top `depth` levels per side
//! are compared with the last written ones every sample and only changed levels are written (`U`); a full
//! snapshot (`S`) is written at the start and every `full_every_ms`. The replayed book is therefore the top of
//! the real book at sample resolution — enough for the chart, the book panel and demo fills near the price.
//!
//! `ReplayReader` reads a recorded day (trades + book, when recorded) and yields the events in time order,
//! streaming line by line so a whole day never has to fit in memory.
use domain_types::{BookEvent, BookEventKind, Decimal, InstrumentKey, LevelUpdate, Side, TradeEvent};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Lines};
use std::path::Path;

pub type Levels = Vec<(Decimal, Decimal)>;

pub struct BookSampler {
    depth: usize,
    full_every_ms: i64,
    last_full: Option<i64>,
    bids: BTreeMap<Decimal, Decimal>,
    asks: BTreeMap<Decimal, Decimal>,
}

impl BookSampler {
    pub fn new(depth: usize, full_every_ms: i64) -> BookSampler {
        BookSampler { depth, full_every_ms, last_full: None, bids: BTreeMap::new(), asks: BTreeMap::new() }
    }

    /// Rows (`kind,side,price,size`) for the book now: asks ascending, bids descending (as `book_levels` gives).
    pub fn sample(&mut self, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> Vec<String> {
        let top = |v: &[(Decimal, Decimal)]| -> BTreeMap<Decimal, Decimal> { v.iter().take(self.depth).copied().collect() };
        let (na, nb) = (top(asks), top(bids));
        let full = self.last_full.map(|t| now_ms - t >= self.full_every_ms).unwrap_or(true);
        let mut rows = vec![];
        if full {
            for (p, s) in nb.iter().rev() { rows.push(format!("S,bid,{p},{s}")); }
            for (p, s) in &na { rows.push(format!("S,ask,{p},{s}")); }
            if rows.is_empty() { return rows; }
            self.last_full = Some(now_ms);
        } else {
            for (side, old, new) in [("bid", &self.bids, &nb), ("ask", &self.asks, &na)] {
                for (p, s) in new { if old.get(p) != Some(s) { rows.push(format!("U,{side},{p},{s}")); } }
                for p in old.keys() { if !new.contains_key(p) { rows.push(format!("U,{side},{p},0")); } }
            }
        }
        self.asks = na;
        self.bids = nb;
        rows
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayEvent {
    Book { ts_ms: i64, event: BookEvent },
    Trade { ts_ms: i64, trade: TradeEvent },
}
impl ReplayEvent {
    pub fn ts_ms(&self) -> i64 { match self { ReplayEvent::Book { ts_ms, .. } | ReplayEvent::Trade { ts_ms, .. } => *ts_ms } }
}

struct BookRows { lines: Lines<BufReader<File>>, pending: Option<(i64, String, LevelUpdate)> }

pub struct ReplayReader {
    key: InstrumentKey,
    trades: Option<Lines<BufReader<File>>>,
    next_trade: Option<ReplayEvent>,
    book: Option<BookRows>,
    next_book: Option<ReplayEvent>,
}

fn parse_level(side: &str, price: &str, size: &str) -> Option<LevelUpdate> {
    let side = match side { "bid" => Side::Bid, "ask" => Side::Ask, _ => return None };
    Some(LevelUpdate { side, price: Decimal::parse(price).ok()?, size: Decimal::parse(size).ok()? })
}

impl ReplayReader {
    /// Open `<dir>/<product>/<day>.csv` and, if present, `<day>.book.csv`. Fails when neither exists.
    pub fn open(dir: &Path, key: InstrumentKey, product: &str, day: &str) -> io::Result<ReplayReader> {
        let base = dir.join(product);
        let open = |name: String| File::open(base.join(name)).ok().map(|f| { let mut l = BufReader::new(f).lines(); let _ = l.next(); l });
        let trades = open(format!("{day}.csv"));
        let book = open(format!("{day}.book.csv")).map(|lines| BookRows { lines, pending: None });
        if trades.is_none() && book.is_none() { return Err(io::Error::new(io::ErrorKind::NotFound, "no recording for this day")); }
        let mut r = ReplayReader { key, trades, next_trade: None, book, next_book: None };
        r.next_trade = r.read_trade();
        r.next_book = r.read_book();
        Ok(r)
    }
    pub fn has_book(&self) -> bool { self.book.is_some() || self.next_book.is_some() }

    fn read_trade(&mut self) -> Option<ReplayEvent> {
        let lines = self.trades.as_mut()?;
        for line in lines.by_ref() {
            let Ok(line) = line else { continue };
            let f: Vec<&str> = line.split(',').collect();
            let [ts, id, price, size, side] = f.as_slice() else { continue };
            let (Ok(ts), Ok(price), Ok(size)) = (ts.parse::<i64>(), Decimal::parse(price), Decimal::parse(size)) else { continue };
            let reported_side = match *side { "buy" => Some(Side::Bid), "sell" => Some(Side::Ask), _ => None };
            let trade = TradeEvent { instrument: self.key.clone(), trade_id: id.to_string(), price, size, reported_side, ts_exchange: ts as i128 * 1_000_000 };
            return Some(ReplayEvent::Trade { ts_ms: ts, trade });
        }
        None
    }

    /// One book event: all rows with the same time stamp and kind.
    fn read_book(&mut self) -> Option<ReplayEvent> {
        let rows = self.book.as_mut()?;
        let mut cur: Option<(i64, String, Vec<LevelUpdate>)> = rows.pending.take().map(|(t, k, l)| (t, k, vec![l]));
        for line in rows.lines.by_ref() {
            let Ok(line) = line else { continue };
            let f: Vec<&str> = line.split(',').collect();
            let [ts, kind, side, price, size] = f.as_slice() else { continue };
            let (Ok(ts), Some(level)) = (ts.parse::<i64>(), parse_level(side, price, size)) else { continue };
            match &mut cur {
                Some((t, k, v)) if *t == ts && k == kind => v.push(level),
                Some(_) => { rows.pending = Some((ts, kind.to_string(), level)); break; }
                None => cur = Some((ts, kind.to_string(), vec![level])),
            }
        }
        let (ts, kind, levels) = cur?;
        let kind = if kind == "S" { BookEventKind::Snapshot } else { BookEventKind::Update };
        Some(ReplayEvent::Book { ts_ms: ts, event: BookEvent { instrument: self.key.clone(), kind, levels, ts_exchange: Some(ts as i128 * 1_000_000) } })
    }

    /// Time of the next event, if any.
    pub fn peek_ts(&self) -> Option<i64> {
        match (&self.next_trade, &self.next_book) {
            (Some(t), Some(b)) => Some(t.ts_ms().min(b.ts_ms())),
            (Some(t), None) => Some(t.ts_ms()),
            (None, Some(b)) => Some(b.ts_ms()),
            (None, None) => None,
        }
    }

    /// The next event in time order (book first when a book event and a trade share a time stamp).
    pub fn next_event(&mut self) -> Option<ReplayEvent> {
        let book_first = match (&self.next_trade, &self.next_book) {
            (Some(t), Some(b)) => b.ts_ms() <= t.ts_ms(),
            (None, Some(_)) => true,
            (Some(_), None) => false,
            (None, None) => return None,
        };
        if book_first { let e = self.next_book.take(); self.next_book = self.read_book(); e } else { let e = self.next_trade.take(); self.next_trade = self.read_trade(); e }
    }
}

/// Time of the last row of a recorded file (reads only its end).
fn last_ts(path: &Path) -> Option<i64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(16_384))).ok()?;
    let mut buf = String::new();
    f.read_to_string(&mut buf).ok()?;
    buf.lines().rev().find_map(|l| l.split(',').next()?.parse::<i64>().ok())
}

/// First and last event time of a recorded day.
pub fn day_range(dir: &Path, key: InstrumentKey, product: &str, day: &str) -> io::Result<(i64, i64)> {
    let r = ReplayReader::open(dir, key, product, day)?;
    let first = r.peek_ts().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty recording"))?;
    let base = dir.join(product);
    let last = [format!("{day}.csv"), format!("{day}.book.csv")].iter().filter_map(|n| last_ts(&base.join(n))).max().unwrap_or(first);
    Ok((first, last.max(first)))
}

/// The newest `max` recorded trades of a pair (all recorded days, newest day first), oldest first — the tick
/// chart's history at start. Each day file is read whole; lines that do not parse are skipped.
pub fn recorded_tail(dir: &Path, key: &InstrumentKey, product: &str, max: usize) -> Vec<TradeEvent> {
    let base = dir.join(product);
    let Ok(rd) = std::fs::read_dir(&base) else { return vec![] };
    let mut days: Vec<String> = rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.len() == 14 && n.ends_with(".csv") && !n.ends_with(".book.csv")).collect();
    days.sort();
    let mut out: Vec<TradeEvent> = vec![];
    for day in days.iter().rev() {
        if out.len() >= max { break; }
        let Ok(text) = std::fs::read_to_string(base.join(day)) else { continue };
        let mut part: Vec<TradeEvent> = vec![];
        for line in text.lines().rev() {
            if out.len() + part.len() >= max { break; }
            let f: Vec<&str> = line.split(',').collect();
            let [ts, id, price, size, side] = f.as_slice() else { continue };
            let (Ok(ts), Ok(price), Ok(size)) = (ts.parse::<i64>(), Decimal::parse(price), Decimal::parse(size)) else { continue };
            let reported_side = match *side { "buy" => Some(Side::Bid), "sell" => Some(Side::Ask), _ => None };
            part.push(TradeEvent { instrument: key.clone(), trade_id: id.to_string(), price, size, reported_side, ts_exchange: ts as i128 * 1_000_000 });
        }
        out.extend(part);
    }
    out.reverse();
    out
}
