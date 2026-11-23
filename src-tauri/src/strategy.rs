// Strategies (blocks strategy-schema, backtesting, M2): files in %APPDATA%\Tickvane\strategies\<id>.json and
// backtests on recordings (ticks + book) or Coinbase candles fetched page by page.
use adapter_coinbase_public::rest;
use domain_types::Decimal;
use market_ingestion::replay::ReplayReader;
use std::path::PathBuf;
use std::time::Duration;
use strategy_core::{Backtest, Candle, Strategy};
use tauri::{AppHandle, Emitter, Manager};

/// Candles a backtest may fetch (≈ 35 days of 1-minute candles).
const MAX_CANDLES: usize = 50_000;

pub(crate) fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().config_dir().map_err(|e| e.to_string())?.join("Tickvane").join("strategies");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// All saved strategies as a JSON array (normalized; files that do not parse are skipped).
#[tauri::command]
pub fn strategy_list(app: AppHandle) -> Result<String, String> {
    let d = dir(&app)?;
    let mut items: Vec<(String, String)> = vec![];
    for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.filter_map(|e| e.ok()) {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("json") { continue; }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        if let Ok(s) = Strategy::parse(&text) { items.push((s.name.to_lowercase(), s.to_json())); }
    }
    items.sort();
    Ok(format!("[{}]", items.into_iter().map(|(_, j)| j).collect::<Vec<_>>().join(",")))
}

/// Check and save a strategy; returns it normalized, or the reason it was refused.
#[tauri::command]
pub fn strategy_save(app: AppHandle, text: String) -> Result<String, String> {
    let s = Strategy::parse(&text)?;
    let d = dir(&app)?;
    let out = s.to_json();
    let tmp = d.join(format!("{}.json.tmp", s.id));
    std::fs::write(&tmp, &out).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, d.join(format!("{}.json", s.id))).map_err(|e| e.to_string())?;
    Ok(out)
}

#[tauri::command]
pub fn strategy_delete(app: AppHandle, id: String) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("bad id".into()); }
    let p = dir(&app)?.join(format!("{id}.json"));
    if p.exists() { std::fs::remove_file(p).map_err(|e| e.to_string())?; }
    Ok(())
}

/// Run a backtest. `source`: "recording" (with `day`, a recorded UTC day of `product`) or "candles" (with `days`
/// back from now and `interval_s` 60 / 300 / 900 / 3600 / 14400 / 86400). Returns the result JSON.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn backtest_run(app: AppHandle, text: String, product: String, source: String, day: Option<String>, days: Option<u32>, interval_s: Option<u32>,
    base_inc: String, quote_inc: String, offset_min: i32, contract: Option<String>) -> Result<String, String> {
    // futures: contract size in base units (nano BTC = 0.01) → longs and shorts with futures fees
    let fut = contract.as_deref().and_then(|c| c.trim().parse::<f64>().ok()).filter(|c| *c > 0.0).map(strategy_core::backtest::FuturesSpec::coinbase_us);
    let s = Strategy::parse(&text)?;
    let bi = Decimal::parse(base_inc.trim()).map_err(|_| "bad_product".to_string())?;
    let qi = Decimal::parse(quote_inc.trim()).map_err(|_| "bad_product".to_string())?;
    match source.as_str() {
        "recording" => {
            let day = day.ok_or_else(|| "no_day".to_string())?;
            let rec = crate::record::dir(&app).ok_or_else(|| "no_recording".to_string())?;
            let key = adapter_coinbase_public::instrument_key(&product).map_err(|_| "bad_product".to_string())?;
            tauri::async_runtime::spawn_blocking(move || {
                let mut r = ReplayReader::open(&rec, key, &product, &day).map_err(|_| "no_recording".to_string())?;
                let has_book = r.has_book();
                let mut b = Backtest::new(s, &product, bi, qi, offset_min, true, 60);
                b.source = format!("recording {day}{}", if has_book { "" } else { " (no book)" });
                while let Some(e) = r.next_event() { b.on_event(e); }
                Ok(b.finish())
            }).await.map_err(|e| e.to_string())?
        }
        "candles" => {
            let iv = interval_s.unwrap_or(300) as i64;
            let (g, k) = rest::granularity_for(iv).ok_or_else(|| "bad_interval".to_string())?;
            if k != 1 { return Err("bad_interval".into()); }
            let days = days.unwrap_or(7).clamp(1, 3650) as i64;
            let now = crate::feed::now_ms() / 1000;
            let from = now - days * 86_400;
            let want = ((now - from) / g.seconds()) as usize;
            if want > MAX_CANDLES { return Err("too_many_candles".into()); }
            let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
            let mut all: Vec<domain_types::Candle> = vec![];
            let mut end = now;
            while end > from {
                let n = (((end - from) / g.seconds()) as u32).clamp(1, 300);
                let body = client.get(rest::candles_url(&product, g, end, n)).send().await.map_err(|_| "network".to_string())?
                    .text().await.map_err(|_| "network".to_string())?;
                let page = rest::parse_candles(&product, g, &body, crate::feed::now_ms() as i128 * 1_000_000).map_err(|e| e.provider_message.unwrap_or_else(|| "venue_error".into()))?;
                if page.is_empty() { break; }
                all.extend(page);
                end -= g.seconds() * n as i64;
                tokio::time::sleep(Duration::from_millis(120)).await; // public REST rate limit
            }
            all.sort_by_key(|c| c.start);
            all.dedup_by_key(|c| c.start);
            let len_ms = g.seconds() * 1000;
            tauri::async_runtime::spawn_blocking(move || {
                let mut b = Backtest::new(s, &product, bi, qi, offset_min, false, iv as u32);
                if let Some(f) = fut { b = b.with_futures(f); }
                b.source = format!("{}candles {}d × {}m", if fut.is_some() { "futures " } else { "" }, days, iv / 60);
                for c in all.iter().filter(|c| c.complete) {
                    b.on_candle(&Candle { start_ms: (c.start / 1_000_000) as i64, len_ms, open: c.open, high: c.high, low: c.low, close: c.close, volume: c.volume });
                }
                Ok(b.finish())
            }).await.map_err(|e| e.to_string())?
        }
        _ => Err("bad_source".into()),
    }
}

/// Complete candles of `product` for the last `days` (oldest first), fetched page by page from the public REST API.
async fn fetch_candles(client: &reqwest::Client, product: &str, g: rest::Granularity, days: i64) -> Result<Vec<Candle>, String> {
    let now = crate::feed::now_ms() / 1000;
    let from = now - days * 86_400;
    let mut all: Vec<domain_types::Candle> = vec![];
    let mut end = now;
    while end > from {
        let n = (((end - from) / g.seconds()) as u32).clamp(1, 300);
        let body = client.get(rest::candles_url(product, g, end, n)).send().await.map_err(|_| "network".to_string())?.text().await.map_err(|_| "network".to_string())?;
        let page = rest::parse_candles(product, g, &body, crate::feed::now_ms() as i128 * 1_000_000).map_err(|e| e.provider_message.unwrap_or_else(|| "venue_error".into()))?;
        if page.is_empty() { break; }
        all.extend(page);
        end -= g.seconds() * n as i64;
        tokio::time::sleep(Duration::from_millis(120)).await; // public REST rate limit
    }
    all.sort_by_key(|c| c.start);
    all.dedup_by_key(|c| c.start);
    let len_ms = g.seconds() * 1000;
    Ok(all.iter().filter(|c| c.complete).map(|c| Candle { start_ms: (c.start / 1_000_000) as i64, len_ms, open: c.open, high: c.high, low: c.low, close: c.close, volume: c.volume }).collect())
}

/// Strategy search: every variant of `strategy_core::search` on 5-minute candles of each pair for `days` days.
/// `pairs`: (pair, base increment, quote increment). Progress goes out as `strategy://search` events
/// {phase: "fetch" | "test", done, total, pair}. Returns {days, tested, picked: [...], near: [...]}.
#[tauri::command]
pub async fn strategy_search(app: AppHandle, pairs: Vec<(String, String, String, String)>, days: Option<u32>, min_win: Option<f64>) -> Result<String, String> {
    use strategy_core::backtest::FuturesSpec;
    use strategy_core::search::{json, near, pick, run_all, PairData, Rules};
    let days = days.unwrap_or(60).clamp(14, 150) as i64;
    let rules = Rules { min_win: min_win.unwrap_or(70.0).clamp(50.0, 95.0), ..Rules::default() };
    // (pair, base increment, quote increment, futures contract size or "")
    let pairs: Vec<(String, Decimal, Decimal, Option<FuturesSpec>)> = pairs.into_iter().take(8).filter_map(|(p, b, q, c)| {
        Some((p, Decimal::parse(b.trim()).ok()?, Decimal::parse(q.trim()).ok()?, c.trim().parse::<f64>().ok().filter(|x| *x > 0.0).map(FuturesSpec::coinbase_us)))
    }).collect();
    if pairs.is_empty() { return Err("bad_product".into()); }
    let (g, _) = rest::granularity_for(300).ok_or_else(|| "bad_interval".to_string())?;
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let mut data: Vec<PairData> = vec![];
    for (i, (p, bi, qi, fut)) in pairs.iter().enumerate() {
        let _ = app.emit("strategy://search", format!("{{\"phase\":\"fetch\",\"done\":{i},\"total\":{},\"pair\":\"{p}\"}}", pairs.len()));
        let c = fetch_candles(&client, p, g, days).await?;
        if c.len() > 288 * 7 { data.push(PairData { product: p.clone(), base_inc: *bi, quote_inc: *qi, candles: c, futures: *fut }); }
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let progress = |n: usize, total: usize, p: &str| {
            if n % 10 == 0 || n == total { let _ = app2.emit("strategy://search", format!("{{\"phase\":\"test\",\"done\":{n},\"total\":{total},\"pair\":\"{p}\"}}")); }
        };
        let all = run_all(&data, &progress);
        let picked: Vec<String> = pick(all.clone(), &rules, 5).iter().map(json).collect();
        let misses: Vec<String> = if picked.len() < 5 { near(&all, &rules, 5 - picked.len()).iter().map(json).collect() } else { vec![] };
        Ok(format!("{{\"days\":{days},\"tested\":{},\"min_win\":{},\"picked\":[{}],\"near\":[{}]}}", all.len(), rules.min_win, picked.join(","), misses.join(",")))
    }).await.map_err(|e| e.to_string())?
}
