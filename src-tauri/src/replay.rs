// Replay of a recorded day (block stream-capture, M2). The live feed of the window stops; a replay task reads
// %APPDATA%\Tickvane\recordings\<PAIR>\<day>.csv (+ .book.csv) and feeds a fresh MarketSession at the chosen
// speed; the usual emitter draws chart, tape and book from it with the replay clock. Demo commands go to a
// separate replay account (10 000 USD, never saved) while it plays. Leaving = start_feed of a pair or replay_stop.
use crate::demo::DemoState;
use crate::feed::{self, Clock, FeedState};
use domain_types::InstrumentKey;
use execution_engine::Engine;
use market_ingestion::replay::{day_range, ReplayEvent, ReplayReader};
use market_ingestion::{wire, MarketSession};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

const SPEEDS: [u32; 6] = [1, 2, 5, 20, 100, 500];
const INTERVAL_NS: i128 = 60_000_000_000;

#[derive(Clone)]
struct Ctl { product: String, day: String, start: i64, end: i64, pos: i64, speed: u32, paused: bool, seek: Option<i64>, finished: bool, has_book: bool }

#[derive(Default)]
pub struct ReplayState { ctl: Mutex<Option<Ctl>> }

/// Run `f` on the replay control under its lock (None when the state is missing or poisoned).
fn with_ctl<R>(app: &AppHandle, f: impl FnOnce(&mut Option<Ctl>) -> R) -> Option<R> {
    let st = app.try_state::<ReplayState>()?;
    let mut g = st.ctl.lock().ok()?;
    let r = f(&mut *g);
    drop(g);
    Some(r)
}

fn status_json(c: &Option<Ctl>) -> String {
    match c {
        None => "{\"active\":false}".to_string(),
        Some(c) => format!(
            "{{\"active\":true,\"product\":{},\"day\":{},\"start\":{},\"end\":{},\"clock\":{},\"speed\":{},\"paused\":{},\"finished\":{},\"has_book\":{}}}",
            wire::esc(&c.product), wire::esc(&c.day), c.start, c.end, c.pos, c.speed, c.paused, c.finished, c.has_book
        ),
    }
}

/// Back to live trading: commands go to the demo account again. Called by start_feed and replay_stop.
pub fn leave(app: &AppHandle) {
    if let Some(d) = app.try_state::<DemoState>() { d.in_replay.store(false, Ordering::SeqCst); }
    with_ctl(app, |c| *c = None);
}

/// Recorded days: [{"product","day","trade_bytes","book_bytes"}], newest first.
#[tauri::command]
pub fn replay_days(app: AppHandle) -> String {
    let Some(dir) = crate::record::dir(&app) else { return "[]".to_string() };
    let days = storage_audit::TradeRecorder::new(dir).days();
    let items: Vec<String> = days.iter().map(|d| format!("{{\"product\":{},\"day\":{},\"trade_bytes\":{},\"book_bytes\":{}}}",
        wire::esc(&d.product), wire::esc(&d.day), d.trade_bytes, d.book_bytes)).collect();
    format!("[{}]", items.join(","))
}

/// Start playing `day` of `product` from its beginning (stops the live feed of the window).
#[tauri::command]
pub fn replay_start(app: AppHandle, feed: State<'_, FeedState>, product: String, day: String) -> Result<String, String> {
    let key = crate::md::instrument_key(&product).map_err(|_| "bad_product".to_string())?;
    let dir = crate::record::dir(&app).ok_or_else(|| "no_recording".to_string())?;
    let (start, end) = day_range(&dir, key.clone(), &product, &day).map_err(|_| "no_recording".to_string())?;
    let has_book = ReplayReader::open(&dir, key.clone(), &product, &day).map(|r| r.has_book()).unwrap_or(false);

    // stop the live feed (and an earlier replay); the window starts its series over
    let gen = feed.generation.fetch_add(1, Ordering::SeqCst) + 1;
    feed.epoch.fetch_add(1, Ordering::SeqCst);
    let session = Arc::new(Mutex::new(MarketSession::new(key.clone(), INTERVAL_NS)));
    let mut cur = feed.current.lock().map_err(|_| "busy".to_string())?;
    *cur = Some((product.clone(), session.clone()));
    drop(cur);

    // a fresh replay account with the owner's risk limits
    let demo = app.state::<DemoState>();
    let risk = demo.engine.lock().map(|e| e.risk.clone()).unwrap_or_default();
    let mut fresh = Engine::default_demo();
    fresh.sandbox = true;
    fresh.fut_rates = crate::demo::fut_rates();
    fresh.margin_rates = crate::demo::margin_rates();
    fresh.risk = risk;
    fresh.set_clock(start);
    let mut acc = demo.replay.lock().map_err(|_| "busy".to_string())?;
    *acc = fresh;
    drop(acc);
    demo.replay_clock.store(start, Ordering::SeqCst);
    demo.in_replay.store(true, Ordering::SeqCst);

    let ctl = Ctl { product: product.clone(), day: day.clone(), start, end, pos: start, speed: 1, paused: false, seek: None, finished: false, has_book };
    let json = status_json(&Some(ctl.clone()));
    with_ctl(&app, |c| *c = Some(ctl));
    feed.send_full.store(true, Ordering::SeqCst);

    let src = demo.replay_clock.clone();
    let clock: Clock = Arc::new(move || src.load(Ordering::SeqCst));
    tauri::async_runtime::spawn(feed::emitter(app.clone(), session.clone(), key.to_string(), product.clone(), gen, feed.generation.clone(), feed.send_full.clone(),
        feed.step.clone(), feed.mode.clone(), clock, feed.epoch.clone(), false));
    tauri::async_runtime::spawn(run(app.clone(), session, key, product, day, dir, gen, feed.generation.clone()));
    Ok(json)
}

/// Speed (1, 2, 5, 20, 100, 500), pause, jump to a time (ms) of the day. Returns the status.
#[tauri::command]
pub fn replay_control(app: AppHandle, speed: Option<u32>, paused: Option<bool>, seek_ms: Option<i64>) -> Result<String, String> {
    let out = with_ctl(&app, |c| {
        if let Some(x) = c.as_mut() {
            if let Some(s) = speed { if SPEEDS.contains(&s) { x.speed = s; } }
            if let Some(p) = paused { x.paused = p; }
            if let Some(t) = seek_ms { x.seek = Some(t); }
        }
        status_json(c)
    });
    out.ok_or_else(|| "busy".to_string())
}

/// {"active":false} or the replay status (clock = replay time in ms).
#[tauri::command]
pub fn replay_status(app: AppHandle) -> String {
    with_ctl(&app, |c| status_json(c)).unwrap_or_else(|| "{\"active\":false}".to_string())
}

/// Stop the replay; the window then starts the live feed again (start_feed).
#[tauri::command]
pub fn replay_stop(app: AppHandle, feed: State<'_, FeedState>) {
    feed.generation.fetch_add(1, Ordering::SeqCst);
    let mut cur = feed.current.lock().ok();
    if let Some(c) = cur.as_mut() { **c = None; }
    drop(cur);
    leave(&app);
}

fn apply(session: &Arc<Mutex<MarketSession>>, e: ReplayEvent) {
    let Ok(mut s) = session.lock() else { return };
    match e {
        ReplayEvent::Book { ts_ms, event } => s.on_book(&event, ts_ms),
        ReplayEvent::Trade { ts_ms, trade } => s.on_trades(std::slice::from_ref(&trade), ts_ms),
    };
    drop(s);
}

#[allow(clippy::too_many_arguments)]
async fn run(app: AppHandle, session: Arc<Mutex<MarketSession>>, key: InstrumentKey, product: String, day: String, dir: PathBuf, gen: u64, current: Arc<AtomicU64>) {
    let open = || ReplayReader::open(&dir, key.clone(), &product, &day).ok();
    let Some(mut reader) = open() else { return };
    let mut pending: Option<ReplayEvent> = None;
    let clock = app.state::<DemoState>().replay_clock.clone();
    let epoch = app.state::<FeedState>().epoch.clone();
    let send_full = app.state::<FeedState>().send_full.clone();
    let mut tick = tokio::time::interval(Duration::from_millis(25));
    let mut last = Instant::now();
    while current.load(Ordering::SeqCst) == gen {
        tick.tick().await;
        let taken = with_ctl(&app, |c| { let snap = c.clone(); if let Some(x) = c.as_mut() { x.seek = None; } snap });
        let Some(Some(c)) = taken else { break };
        let mut pos = c.pos;
        if let Some(t) = c.seek {
            let t = t.clamp(c.start, c.end);
            if t < pos {
                // rewind: read the day again into a fresh session
                match open() { Some(r) => reader = r, None => break }
                pending = None;
                let fresh = MarketSession::new(key.clone(), INTERVAL_NS);
                let mut s = match session.lock() { Ok(s) => s, Err(_) => break };
                *s = fresh;
                drop(s);
            }
            // fast-forward without pacing, in chunks so the window keeps drawing
            let mut n = 0usize;
            loop {
                let Some(e) = pending.take().or_else(|| reader.next_event()) else { break };
                if e.ts_ms() > t { pending = Some(e); break; }
                apply(&session, e);
                n += 1;
                if n % 20_000 == 0 { tokio::task::yield_now().await; }
            }
            // skipped trades must not fill the replay account's orders
            let mut s = match session.lock() { Ok(s) => s, Err(_) => break };
            let _ = s.take_new_trades();
            drop(s);
            pos = t;
            epoch.fetch_add(1, Ordering::SeqCst);
            send_full.store(true, Ordering::SeqCst);
            last = Instant::now();
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_millis() as i64;
        last = now;
        if !c.paused {
            pos += dt * c.speed as i64;
            loop {
                let Some(e) = pending.take().or_else(|| reader.next_event()) else { break };
                if e.ts_ms() > pos { pending = Some(e); break; }
                apply(&session, e);
            }
        }
        let finished = pending.is_none() && reader.peek_ts().is_none();
        if finished || pos > c.end { pos = pos.min(c.end); }
        clock.store(pos, Ordering::SeqCst);
        with_ctl(&app, |x| { if let Some(x) = x.as_mut() { x.pos = pos; x.finished = finished; } });
    }
}
