// Tick chart history at start (the tick chart is the terminal's main chart). When a pair opens:
//  1. the venue's public trades (REST `ticker`) are paged backward from now, 1000 per request, about 7 requests
//     a second, and put in front of the live trades about every 1.5 s, so the chart grows to the left while it loads;
//  2. paging stops once it reaches the newest trade of the app's own recording of this pair (Settings → Data, or
//     favourites recorded in the background), and the recorded trades older than that are added at once;
//  3. it stops at the chosen number of trades (Settings → Data → «Тиков в истории при старте»), after 7 days back,
//     or when another pair is opened.
// Sides of history trades come from the tick rule (there is no book of that time). The snapshot carries
// "tick_hist": [from recordings, from the venue, loading].
use adapter_coinbase_public::rest;
use domain_types::TradeEvent;
use market_ingestion::MarketSession;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, State};

/// Choices offered in Settings; the default is the second.
pub const TARGETS: [usize; 4] = [10_000, 50_000, 100_000, 200_000];
pub const DEFAULT_TARGET: usize = 50_000;
/// Pause between REST requests (public limit is about 10 a second).
const PAUSE_MS: u64 = 140;
/// How far back one request window reaches, and how many empty windows end the search (7 days).
const WINDOW_S: i64 = 86_400;
const MAX_EMPTY: u32 = 7;
const FLUSH_MS: u128 = 1_500;

pub struct TickHistState { pub target: Arc<AtomicUsize> }
impl Default for TickHistState { fn default() -> Self { TickHistState { target: Arc::new(AtomicUsize::new(DEFAULT_TARGET)) } } }

/// Trades of history to load when a pair opens (rounded to the nearest offered choice).
#[tauri::command]
pub fn tick_history_set(st: State<'_, TickHistState>, n: u32) {
    let n = n as usize;
    let pick = TARGETS.iter().copied().min_by_key(|t| t.abs_diff(n)).unwrap_or(DEFAULT_TARGET);
    st.target.store(pick, Ordering::Relaxed);
}

fn flush(session: &Arc<Mutex<MarketSession>>, buf: &mut Vec<TradeEvent>, none: &HashSet<String>) {
    if buf.is_empty() { return; }
    if let Ok(mut s) = session.lock() { s.add_history(std::mem::take(buf), none); }
}

pub async fn load(app: AppHandle, session: Arc<Mutex<MarketSession>>, product: String, gen: u64, current: Arc<AtomicU64>, target: usize) {
    let target = target.clamp(1_000, market_ingestion::TICK_RING);
    let alive = || current.load(Ordering::SeqCst) == gen;
    let Some(key) = session.lock().ok().map(|s| s.instrument.clone()) else { return };
    if let Ok(mut s) = session.lock() { s.set_hist_loading(true); }

    // own recordings: read first (local and quick), added after the venue's part, which is newer
    let mut rec: Vec<TradeEvent> = match crate::record::dir(&app) {
        Some(dir) => market_ingestion::replay::recorded_tail(&dir, &key, &product, target),
        None => vec![],
    };
    let rec_last = rec.last().map(|t| t.ts_exchange);
    let none: HashSet<String> = HashSet::new();

    let mut got = 0usize;
    // Kraken perpetuals (owner 2026-12-06 «рыночные данные на перпах не сохраняются»): their public history goes
    // backwards, 100 trades a page, up to 7 days; up to 40 pages, stopping at the own recording
    if crate::md::kr_fut(&product) {
        if let Some(client) = crate::md::client(15) {
            let mut last: Option<String> = None;
            let mut buf: Vec<TradeEvent> = vec![];
            let mut seen: HashSet<String> = HashSet::new();
            let mut fails = 0u32;
            for _ in 0..40 {
                if !alive() || got >= target { break; }
                let url = adapter_kraken_public::futures::history_url(&product, last.as_deref());
                let body = match client.get(url).send().await { Ok(r) => r.text().await.unwrap_or_default(), Err(_) => String::new() };
                match adapter_kraken_public::futures::parse_history(&product, &body) {
                    Ok((page, oldest)) if !page.is_empty() => {
                        fails = 0;
                        let reached = rec_last.is_some_and(|r| page[0].ts_exchange <= r);
                        let fresh: Vec<TradeEvent> = page.into_iter().filter(|t| seen.insert(t.trade_id.clone())).filter(|t| !rec_last.is_some_and(|r| t.ts_exchange <= r)).collect();
                        if fresh.is_empty() && oldest == last { break; }
                        got += fresh.len();
                        buf.extend(fresh);
                        if reached || oldest.is_none() { break; }
                        last = oldest;
                    }
                    Ok(_) => break,
                    Err(_) => { fails += 1; if fails > 4 { break; } tokio::time::sleep(Duration::from_millis(1_500)).await; continue; }
                }
                // the first pages show at once, the rest every few pages
                if buf.len() >= 300 { buf.sort_by_key(|t| t.ts_exchange); flush(&session, &mut buf, &none); }
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
            if alive() { buf.sort_by_key(|t| t.ts_exchange); flush(&session, &mut buf, &none); }
        }
    } else if crate::md::kraken() {
        if let Some(client) = crate::md::client(15) {
            let mut since: i128 = (crate::feed::now_ms() as i128 - 1_800_000) * 1_000_000;
            let mut buf: Vec<TradeEvent> = vec![];
            let mut fails = 0u32;
            let mut seen: HashSet<String> = HashSet::new();
            for _ in 0..60 {
                if !alive() || got >= target { break; }
                match crate::md::kr_trades(&client, &product, since).await {
                    Ok((page, last)) => {
                        fails = 0;
                        let n = page.len();
                        let fresh: Vec<TradeEvent> = page.into_iter().filter(|t| seen.insert(t.trade_id.clone())).filter(|t| !rec_last.is_some_and(|r| t.ts_exchange <= r)).collect();
                        got += fresh.len();
                        buf.extend(fresh);
                        flush(&session, &mut buf, &none);
                        match last { Some(l) if l > since && n >= 1000 => since = l, _ => break }
                    }
                    // Kraken limits public calls (the analysis and charts ask too): wait longer and try again
                    Err(_) => { fails += 1; if fails > 12 { break; } tokio::time::sleep(Duration::from_millis(2_000 * fails.min(5) as u64)).await; }
                }
                tokio::time::sleep(Duration::from_millis(1_100)).await;
            }
        }
    } else if let Ok(client) = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build() {
        let mut seen: HashSet<String> = HashSet::new();
        let mut end_s = crate::feed::now_ms() / 1000 + 1;
        let mut empty = 0u32;
        let mut fails = 0u32;
        let mut buf: Vec<TradeEvent> = vec![];
        let mut last_flush = Instant::now();
        while alive() && got < target {
            let url = rest::market_trades_url(&product, rest::TRADES_PAGE, end_s - WINDOW_S, end_s);
            let body = match client.get(url).send().await {
                Ok(r) => r.text().await.unwrap_or_default(),
                Err(_) => String::new(),
            };
            let page = match rest::parse_market_trades(&product, &body) {
                Ok(p) => { fails = 0; p }
                Err(_) => {
                    // rate limit or network: wait and try again, give up after a few
                    fails += 1;
                    if fails > 4 { break; }
                    tokio::time::sleep(Duration::from_millis(1_500)).await;
                    continue;
                }
            };
            if page.is_empty() {
                empty += 1;
                if empty >= MAX_EMPTY { break; }
                end_s -= WINDOW_S;
                continue;
            }
            empty = 0;
            let oldest_ns = page.iter().map(|t| t.ts_exchange).min().unwrap_or(0);
            let oldest_s = oldest_ns.div_euclid(1_000_000_000) as i64;
            let mut fresh: Vec<TradeEvent> = page.into_iter().filter(|t| seen.insert(t.trade_id.clone())).collect();
            // reached the own recording: the rest comes from there
            let reached = rec_last.is_some_and(|r| oldest_ns <= r);
            if let Some(r) = rec_last { if reached { fresh.retain(|t| t.ts_exchange > r); } }
            let room = target - got;
            if fresh.len() > room {
                fresh.sort_by_key(|t| std::cmp::Reverse(t.ts_exchange));
                fresh.truncate(room);
            }
            // the next window ends at the oldest second seen (+1 while it still gave new trades: that second may hold more)
            end_s = if fresh.is_empty() { oldest_s.min(end_s - 1) } else { (oldest_s + 1).min(end_s) };
            got += fresh.len();
            buf.extend(fresh);
            if last_flush.elapsed().as_millis() >= FLUSH_MS { flush(&session, &mut buf, &none); last_flush = Instant::now(); }
            if reached { break; }
            tokio::time::sleep(Duration::from_millis(PAUSE_MS)).await;
        }
        if alive() { flush(&session, &mut buf, &none); }
    }

    if alive() {
        let room = target.saturating_sub(got);
        if rec.len() > room { rec.drain(..rec.len() - room); }
        if !rec.is_empty() {
            let ids: HashSet<String> = rec.iter().map(|t| t.trade_id.clone()).collect();
            if let Ok(mut s) = session.lock() { s.add_history(rec, &ids); }
        }
    }
    if let Ok(mut s) = session.lock() { s.set_hist_loading(false); }
}
