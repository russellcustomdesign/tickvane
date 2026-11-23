// Market recording (block stream-capture, first step): public trades of the open pair and of pairs watched in
// the background, written to %APPDATA%\Tickvane\recordings\<PAIR>\<YYYY-MM-DD>.csv when switched on.
use domain_types::{Side, TradeEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use storage_audit::TradeRecorder;
use tauri::{AppHandle, Manager, State};

pub struct RecState { rec: Mutex<Option<TradeRecorder>>, on: AtomicBool }

impl RecState {
    pub fn new(app: &AppHandle) -> RecState {
        let rec = app.path().config_dir().ok().map(|d| TradeRecorder::new(d.join("Tickvane").join("recordings")));
        RecState { rec: Mutex::new(rec), on: AtomicBool::new(false) }
    }
}

/// Called with every batch of new trades (open pair and background pairs).
pub fn trades(app: &AppHandle, product: &str, trades: &[TradeEvent]) {
    let Some(st) = app.try_state::<RecState>() else { return };
    if !st.on.load(Ordering::Relaxed) || trades.is_empty() { return; }
    let Ok(mut g) = st.rec.lock() else { return };
    let Some(r) = g.as_mut() else { return };
    for t in trades {
        let side = match t.reported_side { Some(Side::Bid) => "buy", Some(Side::Ask) => "sell", None => "" };
        let _ = r.write(product, (t.ts_exchange / 1_000_000) as i64, &t.trade_id, &t.price.to_string(), &t.size.to_string(), side);
    }
    let _ = r.flush();
}

#[tauri::command]
pub fn record_set(st: State<'_, RecState>, on: bool) { st.on.store(on, Ordering::Relaxed); }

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
