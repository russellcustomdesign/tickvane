// «Визуальные стратегии» (owner 2026-11-26): candles of the asked timeframes from Coinbase (cached 60 s per pair and
// timeframe), the patterns strategy_core::patterns finds on them (plain rules, no AI), returned to the chart as JSON.
// Levels are searched on the «levels» timeframes (15 m, 4 h by default), figures on the «figures» ones (15 m, 1 h);
// the UI sends which groups to look for on which timeframe.
use adapter_coinbase_public::rest;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use strategy_core::patterns::{detect, Bar, KINDS};

type Cache = Mutex<BTreeMap<(String, i64), (i64, Vec<Bar>)>>;
fn cache() -> &'static Cache { static C: OnceLock<Cache> = OnceLock::new(); C.get_or_init(|| Mutex::new(BTreeMap::new())) }

fn num(d: &domain_types::Decimal) -> f64 { d.to_string().parse().unwrap_or(f64::NAN) }

/// The pair's last `need` candles of one timeframe (seconds; up to 1000, fetched 350 per request, newest first), from
/// the cache when younger than a minute and long enough.
async fn bars(client: &reqwest::Client, product: &str, tf: i64, need: usize) -> Result<Vec<Bar>, String> {
    let now = crate::demo::now_ms();
    let need = need.clamp(30, 1000);
    if let Some((at, b)) = cache().lock().ok().and_then(|c| c.get(&(product.to_string(), tf)).cloned()) {
        if now - at < 60_000 && b.len() >= need { return Ok(b); }
    }
    let (g, _) = rest::granularity_for(tf).ok_or("timeframe")?;
    let mut all: Vec<Bar> = vec![];
    let mut end = now / 1000;
    while all.len() < need {
        let url = rest::candles_url(product, g, end, 350);
        let body = client.get(&url).send().await.map_err(|e| e.to_string())?.bytes().await.map_err(|e| e.to_string())?;
        let mut c = rest::parse_candles(product, g, &String::from_utf8_lossy(&body), now as i128 * 1_000_000)
            .map_err(|e| format!("{} {}", e.provider_code.unwrap_or_default(), e.provider_message.unwrap_or_default()))?;
        if c.is_empty() { break; }
        c.sort_by_key(|x| x.start);
        let page: Vec<Bar> = c.iter().map(|x| Bar { t: (x.start / 1_000_000_000) as i64, o: num(&x.open), h: num(&x.high), l: num(&x.low), c: num(&x.close), v: num(&x.volume) })
            .filter(|x| x.c.is_finite() && x.c > 0.0).collect();
        let first = page.first().map(|x| x.t).unwrap_or(end);
        let older: Vec<Bar> = page.into_iter().filter(|x| all.first().map(|f| x.t < f.t).unwrap_or(true)).collect();
        if older.is_empty() { break; }
        all.splice(0..0, older);
        if first >= end { break; }
        end = first;
    }
    if let Ok(mut m) = cache().lock() {
        if m.len() > 200 { m.clear(); }
        m.insert((product.to_string(), tf), (now, all.clone()));
    }
    Ok(all)
}

/// `req`: [[timeframe seconds, candles to read, [groups…]], …] — each visual strategy has its own timeframes and
/// candle count (owner 2026-11-26). Returns {"patterns":[…],"errors":["900: …"],"at":ms}.
#[tauri::command]
pub async fn patterns_get(product: String, req: Vec<(i64, i64, Vec<String>)>) -> Result<String, String> {
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let (mut pats, mut errs) = (vec![], vec![]);
    for (tf, n, kinds) in req.iter().take(24) {
        let kinds: Vec<&str> = KINDS.iter().copied().filter(|k| kinds.iter().any(|x| x == k)).collect();
        if kinds.is_empty() { continue; }
        let n = (*n).clamp(30, 1000) as usize;
        match bars(&client, &product, *tf, n).await {
            Ok(b) => { let from = b.len().saturating_sub(n); pats.extend(detect(&b[from..], *tf, &kinds).iter().map(|p| p.to_json())) }
            Err(e) => errs.push(strategy_core::json::esc(&format!("{tf}: {e}"))),
        }
    }
    Ok(format!("{{\"patterns\":[{}],\"errors\":[{}],\"at\":{}}}", pats.join(","), errs.join(","), crate::demo::now_ms()))
}
