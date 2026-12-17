// Market recording (block stream-capture): when switched on, public trades of the open pair and of pairs watched
// in the background go to %APPDATA%\Tickvane\recordings\<PAIR>\<YYYY-MM-DD>.csv, and the order book of the open
// pair (top 25 levels per side, sampled twice a second, full snapshot every minute) to <YYYY-MM-DD>.book.csv.
// Days older than the chosen number of days are deleted (checked hourly).
use domain_types::{Side, TradeEvent};
use market_ingestion::replay::BookSampler;
use market_ingestion::MarketSession;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::Mutex;
use storage_audit::TradeRecorder;
use tauri::{AppHandle, Manager, State};

const BOOK_DEPTH: usize = 25;
const BOOK_EVERY_MS: i64 = 500;
const BOOK_FULL_MS: i64 = 60_000;

pub struct RecState {
    rec: Mutex<Option<TradeRecorder>>,
    on: AtomicBool,
    /// per pair: (last sample time, sampler)
    samplers: Mutex<HashMap<String, (i64, BookSampler)>>,
    keep_days: AtomicU32,
    last_prune: AtomicI64,
    /// Favourite pairs' trades are recorded in the background (even with recording off) — the tick chart's history.
    fav_on: AtomicBool,
    fav: Mutex<BTreeSet<String>>,
    /// Pairs passing the market-analysis filters (the scanner's watched pairs) are recorded too — history the AI
    /// studies (owner 2026-11-25: «сохранение графиков тиковых, чтобы модель могла обучатся»).
    filters_on: AtomicBool,
    /// Pairs the tick strategies watch and pairs with demo orders or positions (refreshed every few seconds): always
    /// recorded, so the tick chart shows the history around the entries (owner 2026-12-03 «не вижу всю историю тиков,
    /// на входящие монеты хочу посмотреть где были входы»).
    traded: Mutex<(i64, BTreeSet<String>)>,
}

impl RecState {
    pub fn new(app: &AppHandle) -> RecState {
        let rec = crate::venue::dir(app).map(|d| TradeRecorder::new(d.join("recordings")));
        RecState { rec: Mutex::new(rec), on: AtomicBool::new(false), samplers: Mutex::new(HashMap::new()), keep_days: AtomicU32::new(30), last_prune: AtomicI64::new(0), fav_on: AtomicBool::new(true), fav: Mutex::new(BTreeSet::new()), filters_on: AtomicBool::new(false), traded: Mutex::new((0, BTreeSet::new())) }
    }
}

/// Record the scanner's watched pairs (passing a filter) or not.
#[tauri::command]
pub fn record_filters(st: State<'_, RecState>, on: bool) { st.filters_on.store(on, Ordering::Relaxed); }

/// Trades the scanner sees for a pair that passes a filter: recorded when that is switched on.
pub fn scan_trades(app: &AppHandle, product: &str, trades: &[TradeEvent]) {
    let Some(st) = app.try_state::<RecState>() else { return };
    if !st.filters_on.load(Ordering::Relaxed) || st.on.load(Ordering::Relaxed) || is_fav(&st, product) { return; }
    write(&st, product, trades);
}

/// Called with every batch of new trades (open pair and background pairs).
pub fn trades(app: &AppHandle, product: &str, trades: &[TradeEvent]) {
    let Some(st) = app.try_state::<RecState>() else { return };
    if trades.is_empty() { return; }
    // Kraken perpetuals are always recorded (owner 2026-12-06 «рыночные данные на перпах не сохраняются»): the venue
    // keeps only a week of their trades and gives them back slowly; the chart reads the own recording first
    if !st.on.load(Ordering::Relaxed) && !is_fav(&st, product) && !crate::md::kr_fut(product) && !is_traded(app, &st, product) { return; }
    write(&st, product, trades);
}

/// Does a strategy watch the pair, or is there a demo order or position on it?
fn is_traded(app: &AppHandle, st: &RecState, product: &str) -> bool {
    let now = crate::feed::now_ms();
    let stale = st.traded.lock().map(|g| now - g.0 > 5_000).unwrap_or(false);
    if stale {
        let mut set: BTreeSet<String> = crate::ticks::pairs(app).into_iter().collect();
        if let Some(d) = app.try_state::<crate::demo::DemoState>() {
            if let Ok(e) = d.engine.lock() { set.extend(e.active_products()); }
        }
        if let Ok(mut g) = st.traded.lock() { *g = (now, set); }
    }
    st.traded.lock().map(|g| g.1.contains(product)).unwrap_or(false)
}

fn write(st: &RecState, product: &str, trades: &[TradeEvent]) {
    if trades.is_empty() { return; }
    let Ok(mut g) = st.rec.lock() else { return };
    let Some(r) = g.as_mut() else { return };
    for t in trades {
        let side = match t.reported_side { Some(Side::Bid) => "buy", Some(Side::Ask) => "sell", None => "" };
        let _ = r.write(product, (t.ts_exchange / 1_000_000) as i64, &t.trade_id, &t.price.to_string(), &t.size.to_string(), side);
    }
    let _ = r.flush();
    let now = crate::feed::now_ms();
    if now - st.last_prune.load(Ordering::Relaxed) > 3_600_000 {
        st.last_prune.store(now, Ordering::Relaxed);
        let _ = r.prune(st.keep_days.load(Ordering::Relaxed), now);
    }
}

fn is_fav(st: &RecState, product: &str) -> bool {
    st.fav_on.load(Ordering::Relaxed) && st.fav.lock().map(|f| f.contains(product)).unwrap_or(false)
}

/// Favourite pairs watched in the background for recording (empty when that is off).
pub fn favourites(app: &AppHandle) -> Vec<String> {
    let Some(st) = app.try_state::<RecState>() else { return vec![] };
    if !st.fav_on.load(Ordering::Relaxed) { return vec![]; }
    st.fav.lock().map(|f| f.iter().cloned().collect()).unwrap_or_default()
}

/// Record the favourite pairs' trades in the background (on / off) and the current favourites.
#[tauri::command]
pub fn record_favorites(st: State<'_, RecState>, on: bool, pairs: Vec<String>) {
    st.fav_on.store(on, Ordering::Relaxed);
    let ok = |p: &String| !p.is_empty() && p.len() <= 30 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if let Ok(mut f) = st.fav.lock() { *f = pairs.into_iter().filter(ok).take(200).collect(); }
}

/// Called by the live emitter every 100 ms: samples the open pair's book (see BOOK_EVERY_MS).
pub fn book(app: &AppHandle, product: &str, session: &MarketSession, now_ms: i64) {
    let Some(st) = app.try_state::<RecState>() else { return };
    if !st.on.load(Ordering::Relaxed) || !session.book_synced() { return; }
    let rows = {
        let Ok(mut m) = st.samplers.lock() else { return };
        let (last, sampler) = m.entry(product.to_string()).or_insert_with(|| (0, BookSampler::new(BOOK_DEPTH, BOOK_FULL_MS)));
        if now_ms - *last < BOOK_EVERY_MS { return; }
        *last = now_ms;
        let (asks, bids) = session.book_levels(BOOK_DEPTH);
        sampler.sample(&asks, &bids, now_ms)
    };
    if rows.is_empty() { return; }
    let Ok(mut g) = st.rec.lock() else { return };
    if let Some(r) = g.as_mut() { let _ = r.write_book(product, now_ms, &rows); let _ = r.flush(); };
}

/// Recording on / off and how many days to keep (0 = keep everything).
#[tauri::command]
pub fn record_set(st: State<'_, RecState>, on: bool, keep_days: Option<u32>) {
    // a new run starts with a full book snapshot
    if on && !st.on.load(Ordering::Relaxed) { if let Ok(mut m) = st.samplers.lock() { m.clear(); } }
    st.on.store(on, Ordering::Relaxed);
    if let Some(k) = keep_days { st.keep_days.store(k.min(3650), Ordering::Relaxed); st.last_prune.store(0, Ordering::Relaxed); }
}

/// Close the recording files before they are deleted (Settings → Storage); the next write opens new ones and the
/// next book sample is a full snapshot.
pub fn close_files(app: &AppHandle) {
    let Some(st) = app.try_state::<RecState>() else { return };
    if let Ok(mut m) = st.samplers.lock() { m.clear(); }
    let Ok(mut g) = st.rec.lock() else { return };
    if let Some(r) = g.as_mut() { r.close_all(); };
    drop(g);
}

/// Folder of the recordings (replay reads from here).
pub fn dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    let st = app.try_state::<RecState>()?;
    let g = st.rec.lock().ok()?;
    let out = g.as_ref().map(|r| r.dir().to_path_buf());
    drop(g);
    out
}

/// {"on": bool, "bytes": n, "dir": "...", "journal_bytes": n, "journal_dir": "..."} (the journal is always written)
#[tauri::command]
pub fn record_info(st: State<'_, RecState>, demo: State<'_, crate::demo::DemoState>) -> String {
    let mut bytes = 0u64;
    let mut dir = String::new();
    if let Ok(g) = st.rec.lock() {
        if let Some(r) = g.as_ref() { bytes = r.size_on_disk(); dir = r.dir().display().to_string(); }
    }
    let (jb, jd) = demo.journal.as_ref().map(|j| (j.size_on_disk(), j.dir().display().to_string())).unwrap_or_default();
    format!("{{\"on\":{},\"bytes\":{},\"dir\":{},\"journal_bytes\":{},\"journal_dir\":{}}}", st.on.load(Ordering::Relaxed), bytes, market_ingestion::wire::esc(&dir), jb, market_ingestion::wire::esc(&jd))
}
