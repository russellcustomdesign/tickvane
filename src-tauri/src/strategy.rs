// Strategies (blocks strategy-schema, backtesting, M2): files in %APPDATA%\Tickvane\strategies\<id>.json and
// backtests on recordings (ticks + book) or Coinbase candles fetched page by page.
use adapter_coinbase_public::rest;
use domain_types::Decimal;
use market_ingestion::replay::ReplayReader;
use std::path::PathBuf;
use std::time::Duration;
use strategy_core::formula::Def;
use strategy_core::tick::TickStrategy;
use strategy_core::{Backtest, Candle, Strategy};
use tauri::{AppHandle, Manager};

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
        else if let Ok(s) = TickStrategy::parse(&text) { items.push((s.name.to_lowercase(), s.to_json())); }
    }
    items.sort();
    Ok(format!("[{}]", items.into_iter().map(|(_, j)| j).collect::<Vec<_>>().join(",")))
}

/// Check and save a strategy; returns it normalized, or the reason it was refused.
#[tauri::command]
pub fn strategy_save(app: AppHandle, text: String) -> Result<String, String> {
    // tick strategies ({"kind":"tick"}) or candle strategies
    let (id, out) = if text.contains("\"kind\"") && strategy_core::json::parse(&text).ok().and_then(|j| j.str("kind").map(|k| k == "tick")).unwrap_or(false) {
        let s = TickStrategy::parse(&text)?;
        (s.id.clone(), s.to_json())
    } else {
        let s = Strategy::parse(&text)?;
        (s.id.clone(), s.to_json())
    };
    let d = dir(&app)?;
    let tmp = d.join(format!("{id}.json.tmp"));
    std::fs::write(&tmp, &out).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, d.join(format!("{id}.json"))).map_err(|e| e.to_string())?;
    Ok(out)
}

/// The AI test set built into the app (generated with presets/ai-test): strategies and their filters.
const AI_PRESETS: &str = include_str!("ai-presets.json");

/// «Набор ИИ» (owner 2026-11-28: the names did not change after the update — install.cmd was not run): write every
/// «ai-…» strategy of the built-in set (a different file already there is kept as <id>.json.bak-<ms>) and put its
/// filters in place of ours with the same ids (the owner's own filters stay). No need to close the app.
/// Returns {"strategies":n,"changed":n,"filters":n}.
#[tauri::command]
pub fn ai_presets_install(app: AppHandle) -> Result<String, String> {
    let j = strategy_core::json::parse(AI_PRESETS)?;
    let d = dir(&app)?;
    let stamp = crate::demo::now_ms();
    let (mut n, mut changed) = (0, 0);
    for x in j.arr("strategies") {
        let s = TickStrategy::from_json(x)?;
        let out = s.to_json();
        let p = d.join(format!("{}.json", s.id));
        n += 1;
        if let Ok(old) = std::fs::read_to_string(&p) {
            if old == out { continue; }
            std::fs::copy(&p, d.join(format!("{}.json.bak-{stamp}", s.id))).map_err(|e| e.to_string())?;
        }
        let tmp = d.join(format!("{}.json.tmp", s.id));
        std::fs::write(&tmp, &out).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        changed += 1;
    }
    // an older set's strategies and filters this one replaces (owner 2026-11-29: the set by market regime): the files
    // are kept as .bak, the filters are taken away
    let retire: Vec<String> = j.arr("retire").iter().filter_map(|x| if let strategy_core::json::Json::Str(s) = x { Some(s.clone()) } else { None }).filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).collect();
    let mut gone = 0;
    for id in &retire {
        let p = d.join(format!("{id}.json"));
        if p.exists() && std::fs::rename(&p, d.join(format!("{id}.json.bak-{stamp}"))).is_ok() { gone += 1; }
    }
    let fl = j.get("filters").map(strategy_core::json::to_string).unwrap_or_else(|| "[]".into());
    let f = crate::scanner::merge_filters(&app, &fl, &retire)?;
    Ok(format!("{{\"strategies\":{n},\"changed\":{changed},\"filters\":{f},\"retired\":{gone},\"retire\":[{}]}}", retire.iter().map(|x| strategy_core::json::esc(x)).collect::<Vec<_>>().join(",")))
}

fn tickvane_dir(app: &AppHandle) -> Result<PathBuf, String> { Ok(app.path().config_dir().map_err(|e| e.to_string())?.join("Tickvane")) }

/// The strategies window's tree: folders, order, numbers and checkmarks (the UI's JSON, kept as is).
#[tauri::command]
pub fn strategy_layout_get(app: AppHandle) -> Result<String, String> {
    let p = tickvane_dir(&app)?.join("strategy-layout.json");
    Ok(std::fs::read_to_string(p).ok().filter(|t| strategy_core::json::parse(t).is_ok()).unwrap_or_else(|| "{}".into()))
}

#[tauri::command]
pub fn strategy_layout_set(app: AppHandle, text: String) -> Result<(), String> {
    if text.len() > 1_000_000 { return Err("too big".into()); }
    strategy_core::json::parse(&text)?;
    let d = tickvane_dir(&app)?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let tmp = d.join("strategy-layout.json.tmp");
    std::fs::write(&tmp, &text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, d.join("strategy-layout.json")).map_err(|e| e.to_string())
}

/// «Изменения»: every saved parameter change, one line each (logs\strat_edit.log).
#[tauri::command]
pub fn strategy_changes_add(app: AppHandle, lines: Vec<String>) -> Result<(), String> {
    use std::io::Write;
    let d = tickvane_dir(&app)?.join("logs");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(d.join("strat_edit.log")).map_err(|e| e.to_string())?;
    for l in lines.iter().take(1000) { writeln!(f, "{}", l.replace(['\n', '\r'], " ")).map_err(|e| e.to_string())?; }
    Ok(())
}

/// The last `n` lines of the change log, newest last.
#[tauri::command]
pub fn strategy_changes_read(app: AppHandle, n: Option<usize>) -> Result<Vec<String>, String> {
    let p = tickvane_dir(&app)?.join("logs").join("strat_edit.log");
    let text = std::fs::read_to_string(p).unwrap_or_default();
    let all: Vec<String> = text.lines().map(str::to_string).collect();
    let k = n.unwrap_or(500).min(5000);
    Ok(all[all.len().saturating_sub(k)..].to_vec())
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

/// Own indicators (block `indicators`): files in %APPDATA%\Tickvane\indicators\<id>.json. Built-in ones come from
/// `strategy_core::formula::BUILTIN` and cannot be changed or deleted.
pub(crate) fn ind_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().config_dir().map_err(|e| e.to_string())?.join("Tickvane").join("indicators");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// Built-in and own indicators: [{"builtin": bool, "def": {...}}], built-in first, then by name.
#[tauri::command]
pub fn indicator_list(app: AppHandle) -> Result<String, String> {
    let mut out: Vec<String> = Def::builtins_json().into_iter().map(|d| format!("{{\"builtin\":true,\"def\":{d}}}")).collect();
    let mut own: Vec<(String, String)> = vec![];
    for e in std::fs::read_dir(ind_dir(&app)?).map_err(|e| e.to_string())?.filter_map(|e| e.ok()) {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("json") { continue; }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        if let Ok(d) = Def::from_text(&text) { own.push((d.name.to_lowercase(), d.to_json())); }
    }
    own.sort();
    out.extend(own.into_iter().map(|(_, j)| format!("{{\"builtin\":false,\"def\":{j}}}")));
    Ok(format!("[{}]", out.join(",")))
}

/// Check and save an own indicator; returns it normalized, or what is wrong (with the line and position).
#[tauri::command]
pub fn indicator_save(app: AppHandle, text: String) -> Result<String, String> {
    let d = Def::from_text(&text).map_err(|e| e.to_string())?;
    if strategy_core::formula::builtins().iter().any(|b| b.id == d.id) { return Err(format!("{} is a built-in indicator", d.id)); }
    let dir = ind_dir(&app)?;
    let out = d.to_json();
    let tmp = dir.join(format!("{}.json.tmp", d.id));
    std::fs::write(&tmp, &out).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(format!("{}.json", d.id))).map_err(|e| e.to_string())?;
    Ok(out)
}

#[tauri::command]
pub fn indicator_delete(app: AppHandle, id: String) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') { return Err("bad id".into()); }
    let p = ind_dir(&app)?.join(format!("{id}.json"));
    if p.exists() { std::fs::remove_file(p).map_err(|e| e.to_string())?; }
    Ok(())
}

/// Check an indicator on the last `bars` closed candles of `product` at timeframe `tf` (s), with parameter values
/// `params` (missing = defaults). Returns {"times":[s…],"close":[…],"lines":[{"name","values":[…]}],"warmup":n} —
/// or the definition error. Values are null where the indicator is not defined yet.
#[tauri::command]
pub async fn indicator_check(text: String, product: String, tf: u32, params: Option<Vec<f64>>, bars: Option<u32>) -> Result<String, String> {
    let d = Def::from_text(&text).map_err(|e| e.to_string())?;
    let p: Vec<f64> = d.params.iter().enumerate().map(|(i, (_, def))| params.as_ref().and_then(|v| v.get(i).copied()).filter(|x| x.is_finite()).unwrap_or(*def)).collect();
    let want = bars.unwrap_or(300).clamp(50, 1000) as usize;
    let warm = (0..d.lines.len()).map(|i| d.warmup(&p, i)).max().unwrap_or(0);
    let (g, k) = rest::granularity_for(tf as i64).ok_or_else(|| "bad_interval".to_string())?;
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    // venue candles (k per bar when the venue has no such interval) → closed bars of `tf`
    let need = ((want + warm) * k as usize).min(3000);
    let mut all: Vec<domain_types::Candle> = vec![];
    let mut end = crate::feed::now_ms() / 1000;
    while all.len() < need {
        let n = ((need - all.len()) as u32).clamp(1, 300);
        let body = client.get(rest::candles_url(&product, g, end, n)).send().await.map_err(|_| "network".to_string())?.text().await.map_err(|_| "network".to_string())?;
        let page = rest::parse_candles(&product, g, &body, crate::feed::now_ms() as i128 * 1_000_000).map_err(|e| e.provider_message.unwrap_or_else(|| "venue_error".into()))?;
        if page.is_empty() { break; }
        all.extend(page);
        end -= g.seconds() * n as i64;
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    all.sort_by_key(|c| c.start);
    all.dedup_by_key(|c| c.start);
    let f = |x: &Decimal| x.to_string().parse::<f64>().unwrap_or(f64::NAN);
    let mut tb = strategy_core::indicators::TfBars::new(tf, 3000);
    let len_ms = g.seconds() * 1000;
    for c in all.iter().filter(|c| c.complete) { tb.candle((c.start / 1_000_000) as i64, len_ms, f(&c.open), f(&c.high), f(&c.low), f(&c.close), f(&c.volume)); }
    let b = tb.bars();
    let lines = d.compute_all(&p, &b);
    let from = b.len().saturating_sub(want);
    let num = |x: f64| if x.is_finite() { strategy_core::json::num(x) } else { "null".into() };
    let times: Vec<String> = b[from..].iter().map(|x| (x.start / 1000).to_string()).collect();
    let close: Vec<String> = b[from..].iter().map(|x| num(x.c)).collect();
    let ls: Vec<String> = d.lines.iter().zip(&lines).map(|(l, v)| format!("{{\"name\":{},\"values\":[{}]}}", strategy_core::json::esc(&l.name), v[from..].iter().map(|x| num(*x)).collect::<Vec<_>>().join(","))).collect();
    Ok(format!("{{\"times\":[{}],\"close\":[{}],\"lines\":[{}],\"warmup\":{}}}", times.join(","), close.join(","), ls.join(","), warm))
}
