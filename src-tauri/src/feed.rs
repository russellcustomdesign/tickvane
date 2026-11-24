//! Live public Coinbase market data → MarketSession → UI events.
//!
//! Two WebSocket connections per instrument (see adapter docs and ASSUMPTIONS #8):
//!   A: `level2` only — sequence numbers are checked here; a gap forces a reconnect, which brings a fresh snapshot.
//!   B: `market_trades` + `heartbeats` — no gap logic; trades are de-duplicated by id.
//! An emitter task sends a snapshot to the UI every 100 ms (`market://snapshot`), with all candles every 5 s.
//! `market://status` reports connection state per connection.
//! Starting a new feed bumps a generation counter; tasks of an older generation stop themselves.

use adapter_coinbase_public::{self as cb, rest, Channel, Event};
use domain_types::Decimal;
use futures_util::{SinkExt, StreamExt};
use market_ingestion::{wire, MarketSession};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_tungstenite::{connect_async, tungstenite::Message};

const SOURCE: &str = "coinbase/ws";
const STALE_AFTER_MS: i64 = 5_000;
const HISTORY_CANDLES: u32 = 300;

#[derive(Default)]
pub struct FeedState {
    pub(crate) generation: Arc<AtomicU64>,
    /// Order book price grouping chosen in the UI (None = raw levels).
    pub(crate) step: Arc<Mutex<Option<Decimal>>>,
    /// What the chart shows: 1-minute candles, tick line or N-trade bars.
    pub(crate) mode: Arc<Mutex<Option<wire::ChartMode>>>,
    /// Send the whole series on the next emit (history loaded, chart mode changed).
    pub(crate) send_full: Arc<AtomicBool>,
    /// Bumped when the window's data starts over (new feed, replay start, replay rewind): the UI drops its series.
    pub(crate) epoch: Arc<AtomicU64>,
    /// The open product and its live session (demo orders read the book from here).
    pub current: Arc<Mutex<Option<(String, Arc<Mutex<MarketSession>>)>>>,
}

/// Where the emitter takes "now" from: the wall clock (live) or the replay clock.
pub(crate) type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn status(app: &AppHandle, conn: &str, state: &str, detail: &str) {
    let payload = format!("{{\"conn\":{},\"state\":{},\"detail\":{},\"ts_ms\":{}}}", wire::esc(conn), wire::esc(state), wire::esc(detail), now_ms());
    let _ = app.emit("market://status", payload);
}

/// Venue cards for the welcome screen, from the venue registry (single source of truth).
#[tauri::command]
pub fn venues() -> String {
    let reg = venue_registry::manifests::default_registry();
    let mut items = vec![];
    for kind in [venue_registry::VenueKind::Cex, venue_registry::VenueKind::Dex] {
        for m in reg.by_kind(kind) {
            let markets: Vec<String> = m.markets.iter().map(|c| wire::esc(c.market.as_str())).collect();
            items.push(format!(
                "{{\"id\":{},\"name\":{},\"kind\":{},\"state\":{},\"markets\":[{}]}}",
                wire::esc(m.id), wire::esc(m.display_name), wire::esc(if kind == venue_registry::VenueKind::Cex { "cex" } else { "dex" }),
                wire::esc(&format!("{:?}", m.state).to_lowercase()), markets.join(",")
            ));
        }
    }
    format!("[{}]", items.join(","))
}

#[tauri::command]
pub fn start_feed(app: AppHandle, state: State<'_, FeedState>, product: String) -> Result<(), String> {
    let key = cb::instrument_key(&product).map_err(|e| format!("bad product id: {e:?}"))?;
    crate::replay::leave(&app);
    state.epoch.fetch_add(1, Ordering::SeqCst);
    let gen = state.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let current = state.generation.clone();
    if let Ok(mut st) = state.step.lock() { *st = None; }
    let step = state.step.clone();
    let mode = state.mode.clone();
    state.send_full.store(true, Ordering::SeqCst);
    let session = Arc::new(Mutex::new(MarketSession::new(key.clone(), 60_000_000_000)));
    let send_full = state.send_full.clone();
    if let Ok(mut c) = state.current.lock() { *c = Some((product.clone(), session.clone())); }

    // History first (REST), then live connections.
    {
        let (app, session, product, send_full) = (app.clone(), session.clone(), product.clone(), send_full.clone());
        tauri::async_runtime::spawn(async move {
            load_history(&app, &session, &product).await;
            send_full.store(true, Ordering::SeqCst); // show history at once, not at the next periodic refresh
        });
    }
    // tick history (own recordings + the venue's recent trades) in front of the live trades
    let target = app.try_state::<crate::tickhist::TickHistState>().map(|t| t.target.load(Ordering::Relaxed)).unwrap_or(crate::tickhist::DEFAULT_TARGET);
    tauri::async_runtime::spawn(crate::tickhist::load(app.clone(), session.clone(), product.clone(), gen, current.clone(), target));
    tauri::async_runtime::spawn(book_connection(app.clone(), session.clone(), product.clone(), gen, current.clone()));
    tauri::async_runtime::spawn(trades_connection(app.clone(), session.clone(), product.clone(), gen, current.clone()));
    tauri::async_runtime::spawn(tf_loader(app.clone(), session.clone(), product.clone(), gen, current.clone(), mode.clone(), send_full.clone()));
    let clock: Clock = Arc::new(now_ms);
    tauri::async_runtime::spawn(emitter(app, session, key.to_string(), product.clone(), gen, current, send_full, step, mode, clock, state.epoch.clone(), true));
    Ok(())
}

/// Order book price step: "" for raw levels, otherwise a positive decimal such as "0.1" or "10".
#[tauri::command]
pub fn set_book_step(state: State<'_, FeedState>, step: String) -> Result<(), String> {
    let value = if step.trim().is_empty() {
        None
    } else {
        let d = Decimal::parse(step.trim()).map_err(|e| format!("bad step: {e}"))?;
        if d.is_negative() || d.is_zero() { return Err("step must be positive".into()); }
        Some(d)
    };
    if let Ok(mut st) = state.step.lock() { *st = value; }
    Ok(())
}

/// Chart mode: "candles", "ticks" or "n_trades:<N>" (N 1..=10000). The next snapshot carries the whole series.
#[tauri::command]
pub fn set_chart_mode(state: State<'_, FeedState>, mode: String) -> Result<(), String> {
    let m = wire::ChartMode::parse(&mode).ok_or_else(|| format!("bad chart mode: {mode}"))?;
    if let Ok(mut g) = state.mode.lock() { *g = Some(m); }
    state.send_full.store(true, Ordering::SeqCst);
    Ok(())
}

/// Products from the public REST list, as UI JSON (see adapter rest::products_json): `market` "spot" (default)
/// or "futures" (US perpetual-style futures).
#[tauri::command]
pub async fn products(market: Option<String>) -> Result<String, String> {
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let url = if market.as_deref() == Some("futures") { rest::futures_url() } else { rest::products_url("SPOT") };
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    let body = resp.bytes().await.map_err(|e| e.to_string())?;
    let mut list = rest::parse_products(&String::from_utf8_lossy(&body))
        .map_err(|e| format!("{} {}", e.provider_code.unwrap_or_default(), e.provider_message.unwrap_or_default()))?;
    // futures: only the US contracts (ids ending in -CDE); Coinbase International perpetuals (…-PERP-INTX) are not
    // for US accounts and the public feed sends them no live trades or book.
    if market.as_deref() == Some("futures") { list.retain(|p| cb::is_futures(&p.id)); }
    Ok(rest::products_json(&list))
}

#[tauri::command]
pub fn stop_feed(state: State<'_, FeedState>) {
    state.generation.fetch_add(1, Ordering::SeqCst);
}

async fn load_history(app: &AppHandle, session: &Arc<Mutex<MarketSession>>, product: &str) {
    status(app, "history", "loading", "");
    let url = rest::candles_url(product, rest::Granularity::OneMinute, now_ms() / 1000, HISTORY_CANDLES);
    let client = match reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build() {
        Ok(c) => c,
        Err(e) => { status(app, "history", "failed", &e.to_string()); return; }
    };
    let body = match client.get(&url).send().await {
        Ok(r) => match r.bytes().await { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(e) => { status(app, "history", "failed", &e.to_string()); return; } },
        Err(e) => { status(app, "history", "failed", &e.to_string()); return; }
    };
    match rest::parse_candles(product, rest::Granularity::OneMinute, &body, now_ms() as i128 * 1_000_000) {
        Ok(c) => {
            let n = c.len();
            if let Ok(mut s) = session.lock() { s.load_history(c); }
            status(app, "history", "loaded", &n.to_string());
        }
        Err(e) => status(app, "history", "failed", &format!("{} {}", e.provider_code.unwrap_or_default(), e.provider_message.unwrap_or_default())),
    }
}

/// Longer chart intervals (5m … 24h): load the venue's candles when the interval is chosen and refresh them
/// every minute; live 1-minute candles fill in between (MarketSession::candles_tf).
async fn tf_loader(app: AppHandle, session: Arc<Mutex<MarketSession>>, product: String, gen: u64, current: Arc<AtomicU64>, mode: Arc<Mutex<Option<wire::ChartMode>>>, send_full: Arc<AtomicBool>) {
    let client = match reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build() { Ok(c) => c, Err(_) => return };
    let mut last_try: (i64, i64) = (0, 0); // (interval, ms)
    while current.load(Ordering::SeqCst) == gen {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let Some(wire::ChartMode::CandlesTf(i)) = mode.lock().ok().and_then(|m| *m) else { continue };
        let i = i as i64;
        let now = now_ms();
        let loaded = session.lock().ok().and_then(|s| s.tf_loaded());
        let due = match loaded { Some((li, f)) => li != i || now - f > 60_000, None => true };
        // after a failed fetch, wait 30 s before trying the same interval again
        if !due || (last_try.0 == i && now - last_try.1 < 30_000) { continue; }
        let Some((g, k)) = rest::granularity_for(i) else { continue };
        last_try = (i, now);
        let first = loaded.map(|(li, _)| li != i).unwrap_or(true);
        if first { status(&app, "history", "loading", ""); }
        let url = rest::candles_url(&product, g, now / 1000, (300 * k as u32).min(350));
        let body = match client.get(&url).send().await {
            Ok(r) => match r.bytes().await { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(e) => { if first { status(&app, "history", "failed", &e.to_string()); } continue; } },
            Err(e) => { if first { status(&app, "history", "failed", &e.to_string()); } continue; }
        };
        if current.load(Ordering::SeqCst) != gen { break; }
        match rest::parse_candles(&product, g, &body, now as i128 * 1_000_000) {
            Ok(c) => {
                let n = c.len();
                if let Ok(mut s) = session.lock() { s.load_tf_history(i, c, now); }
                if first { status(&app, "history", "loaded", &n.to_string()); send_full.store(true, Ordering::SeqCst); }
            }
            Err(e) => if first { status(&app, "history", "failed", &format!("{} {}", e.provider_code.unwrap_or_default(), e.provider_message.unwrap_or_default())); },
        }
    }
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_millis((1000u64 << attempt.min(5)).min(30_000))
}

async fn book_connection(app: AppHandle, session: Arc<Mutex<MarketSession>>, product: String, gen: u64, current: Arc<AtomicU64>) {
    run_connection(app, session, product, gen, current, "book", vec![Channel::Level2], true).await
}

async fn trades_connection(app: AppHandle, session: Arc<Mutex<MarketSession>>, product: String, gen: u64, current: Arc<AtomicU64>) {
    run_connection(app, session, product, gen, current, "trades", vec![Channel::Heartbeats, Channel::MarketTrades], false).await
}

#[allow(clippy::too_many_arguments)]
async fn run_connection(
    app: AppHandle,
    session: Arc<Mutex<MarketSession>>,
    product: String,
    gen: u64,
    current: Arc<AtomicU64>,
    name: &'static str,
    channels: Vec<Channel>,
    check_sequence: bool,
) {
    let alive = |c: &Arc<AtomicU64>| c.load(Ordering::SeqCst) == gen;
    let mut attempt: u32 = 0;
    let mut first = true;
    while alive(&current) {
        status(&app, name, if first { "connecting" } else { "reconnecting" }, "");
        let ws = match connect_async(cb::PUBLIC_WS_URL).await {
            Ok((ws, _)) => ws,
            Err(e) => {
                status(&app, name, "disconnected", &e.to_string());
                tokio::time::sleep(backoff(attempt)).await;
                attempt += 1;
                continue;
            }
        };
        if check_sequence && !first {
            if let Ok(mut s) = session.lock() { s.on_reconnect(); }
        }
        first = false;
        let (mut tx, mut rx) = ws.split();
        let mut ok = true;
        for ch in &channels {
            if let Err(e) = tx.send(Message::Text(cb::subscribe_message(*ch, &[product.as_str()], true).into())).await {
                status(&app, name, "disconnected", &e.to_string());
                ok = false;
                break;
            }
        }
        if !ok { tokio::time::sleep(backoff(attempt)).await; attempt += 1; continue; }
        status(&app, name, "connected", "");
        attempt = 0;

        let mut check = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
                msg = rx.next() => {
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            let recv = now_ms();
                            match cb::parse_message(text.as_str()) {
                                Ok(m) => {
                                    let mut resync = false;
                                    if let Ok(mut s) = session.lock() {
                                        if check_sequence {
                                            if let Some(q) = m.sequence_num { resync = s.on_sequence(q); }
                                        }
                                        for ev in m.events {
                                            match ev {
                                                Event::Book(b) => s.on_book(&b, recv),
                                                Event::Trades { trades, .. } => s.on_trades(&trades, recv),
                                                _ => {}
                                            }
                                        }
                                    }
                                    if resync {
                                        status(&app, name, "resyncing", "sequence gap");
                                        break;
                                    }
                                }
                                Err(e) => {
                                    status(&app, name, "venue_error", &format!("{} {}", e.provider_code.unwrap_or_default(), e.provider_message.unwrap_or_default()));
                                }
                            }
                        }
                        Some(Ok(Message::Close(_))) | None => { status(&app, name, "disconnected", "closed by venue"); break; }
                        Some(Err(e)) => { status(&app, name, "disconnected", &e.to_string()); break; }
                        Some(Ok(_)) => {}
                    }
                }
                _ = check.tick() => {
                    if !alive(&current) { let _ = tx.close().await; return; }
                }
            }
        }
        let _ = tx.close().await;
        if alive(&current) { tokio::time::sleep(backoff(attempt)).await; attempt += 1; }
    }
}

/// Levels per side in the order book panel.
const BOOK_DEPTH: usize = 100;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn emitter(app: AppHandle, session: Arc<Mutex<MarketSession>>, instrument: String, product: String, gen: u64, current: Arc<AtomicU64>, send_full: Arc<AtomicBool>, step: Arc<Mutex<Option<Decimal>>>, mode: Arc<Mutex<Option<wire::ChartMode>>>,
    clock: Clock, epoch: Arc<AtomicU64>, live: bool) {
    // `live` = real market data (recorded when recording is on); false while a recording plays
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    let mut n: u64 = 0;
    let mut shown_mode: Option<wire::ChartMode> = None;
    let mut shown_rev: u64 = 0;
    while current.load(Ordering::SeqCst) == gen {
        tick.tick().await;
        let now = clock();
        let group = step.lock().map(|g| *g).unwrap_or(None);
        let chart = mode.lock().map(|m| *m).unwrap_or(None).unwrap_or(wire::ChartMode::Candles);
        let payload = match session.lock() {
            Ok(mut s) => {
                s.tick(now as i128 * 1_000_000);
                // public trades → resting demo limit orders of this product
                let fresh = s.take_new_trades();
                if !fresh.is_empty() {
                    crate::demo::on_trades(&app, &product, &fresh, &s);
                    if live { crate::record::trades(&app, &product, &fresh); crate::runtime::on_trades(&app, &product, &fresh); crate::ticks::on_trades(&app, &product, &fresh); }
                }
                if live { crate::record::book(&app, &product, &s, now); }
                let snap = s.snapshot_with_step(BOOK_DEPTH, group, now, STALE_AFTER_MS, 500);
                // all candles every 5 s or when history just arrived; last 2 otherwise
                let full = n % 50 == 0 || send_full.swap(false, Ordering::SeqCst);
                // after a chart-mode switch the whole tick history goes out once; later full refreshes send the recent part
                // older trades were put in front (tick history loading): the whole ring goes out again, as after a switch
                let grown = s.tick_rev() != shown_rev;
                shown_rev = s.tick_rev();
                let switched = shown_mode != Some(chart) || (grown && matches!(chart, wire::ChartMode::Ticks | wire::ChartMode::NTrades(_)));
                shown_mode = Some(chart);
                let full = full || switched;
                let tail = if full { None } else if chart == wire::ChartMode::Ticks { Some(200) } else { Some(2) };
                let ticks_max = if switched { market_ingestion::session::TICK_RING } else { wire::TICKS_SENT };
                let json = wire::snapshot_json_mode_max(&instrument, SOURCE, &s, &snap, chart, tail, ticks_max);
                // deep book for the tape's profile, about 3 times a second
                let json = if chart == wire::ChartMode::Ticks && (n % 3 == 0 || switched) { wire::with_depth(json, &s) } else { json };
                // which data run this is (the UI starts its series over when it changes) and whether it is a replay
                match json.strip_prefix('{') {
                    Some(rest) => format!("{{\"epoch\":{},\"replay\":{},{rest}", epoch.load(Ordering::SeqCst), !live),
                    None => json,
                }
            }
            Err(_) => continue,
        };
        let _ = app.emit("market://snapshot", payload);
        n += 1;
    }
}
