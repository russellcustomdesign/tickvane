// «Новости» (owner 2026-12-05): the economic calendar that moves the market — a separate tab next to Reports in both
// venues' windows — and the AI's estimate, in percent, of whether crypto goes up (long) or down (short) around each
// event, made before the release.
//
// Source: the public weekly calendar of Forex Factory (JSON published by Fair Economy, no key): title, currency,
// time with its offset, impact (High / Medium / Low / Holiday), forecast and previous value. It has no actual values.
// The list is read at most once an hour (the feed asks not to be polled often) and kept in `news-cache.json`.
// Estimates are kept in `news-ai.jsonl` (the last line of an event wins). Both live in the shared folder: the news
// are the same for Coinbase and Kraken.
//
// Automatic estimates: High-impact USD events in the next 24 hours get one estimate; in the last 2 hours before the
// release it is made again if the first is older than 6 hours. Only when the AI is set up; its daily limits apply.

use adapter_coinbase_public::json::{self, Json};
use market_ingestion::wire::esc;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const FEEDS: [&str; 2] = ["https://nfs.faireconomy.media/ff_calendar_thisweek.json", "https://nfs.faireconomy.media/ff_calendar_nextweek.json"];
const REFRESH_MS: i64 = 3_600_000;
const HOUR: i64 = 3_600_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Event { pub id: String, pub title: String, pub country: String, pub at: i64, pub impact: String, pub forecast: String, pub previous: String }

#[derive(Clone, Debug, PartialEq)]
pub struct Estimate { pub long: u32, pub short: u32, pub why: String, pub at: i64 }

#[derive(Default)]
pub struct NewsState { inner: Mutex<Inner> }
#[derive(Default)]
struct Inner { events: Vec<Event>, fetched: i64, error: String, est: HashMap<String, Estimate>, loaded: bool, busy: Vec<String> }

fn now() -> i64 { crate::feed::now_ms() }
fn dir(app: &AppHandle) -> Option<std::path::PathBuf> { crate::venue::root(app) }

/// A stable id of an event: its title, currency and time.
fn id_of(title: &str, country: &str, at: i64) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("{title}|{country}|{at}").bytes() { h ^= b as u64; h = h.wrapping_mul(0x0100_0000_01b3); }
    format!("{h:016x}")
}

/// Events of one feed body (sorted by time later). Holidays and rows without a time are skipped.
pub fn parse_feed(body: &str) -> Result<Vec<Event>, String> {
    let j = json::parse(body).map_err(|e| format!("json at {}: {}", e.pos, e.msg))?;
    let rows = j.arr().ok_or("not a list")?;
    let s = |r: &Json, k: &str| r.get(k).and_then(Json::str).unwrap_or("").trim().to_string();
    Ok(rows.iter().filter_map(|r| {
        let impact = s(r, "impact");
        if impact.eq_ignore_ascii_case("holiday") { return None; }
        let at = (adapter_coinbase_public::time::parse_rfc3339(&s(r, "date"))? / 1_000_000) as i64;
        let (title, country) = (s(r, "title"), s(r, "country"));
        if title.is_empty() { return None; }
        Some(Event { id: id_of(&title, &country, at), title, country, at, impact, forecast: s(r, "forecast"), previous: s(r, "previous") })
    }).collect())
}

/// The AI's answer → estimate: {"long": N, "short": M, "why": "…"} somewhere in the text; long + short = 100.
pub fn parse_estimate(text: &str, at: i64) -> Option<Estimate> {
    let (a, b) = (text.find('{')?, text.rfind('}')?);
    let j = json::parse(text.get(a..=b)?).ok()?;
    let n = |k: &str| j.get(k).and_then(|v| match v { Json::Num(x) => x.parse::<f64>().ok(), Json::Str(x) => x.trim_end_matches('%').trim().parse::<f64>().ok(), _ => None });
    let long = n("long")?.clamp(0.0, 100.0);
    let short = n("short").unwrap_or(100.0 - long).clamp(0.0, 100.0);
    let sum = long + short;
    if sum <= 0.0 { return None; }
    let l = (long * 100.0 / sum).round() as u32;
    Some(Estimate { long: l, short: 100 - l, why: j.get("why").and_then(Json::str).unwrap_or("").trim().to_string(), at })
}

fn load(app: &AppHandle, g: &mut Inner) {
    if g.loaded { return; }
    g.loaded = true;
    let Some(d) = dir(app) else { return };
    if let Ok(t) = std::fs::read_to_string(d.join("news-cache.json")) {
        if let Some((at, body)) = t.split_once('\n') { if let Ok(ev) = parse_feed(body) { g.events = ev; g.fetched = at.trim().parse().unwrap_or(0); } }
    }
    if let Ok(t) = std::fs::read_to_string(d.join("news-ai.jsonl")) {
        for line in t.lines() {
            let Ok(j) = json::parse(line) else { continue };
            let (Some(id), Some(at)) = (j.get("id").and_then(Json::str), j.get("at").and_then(|v| if let Json::Num(x) = v { x.parse::<i64>().ok() } else { None })) else { continue };
            if let Some(e) = parse_estimate(line, at) { g.est.insert(id.to_string(), e); }
        }
    }
}

/// Read the calendar again when the copy is older than an hour (or `force`).
async fn refresh(app: &AppHandle, force: bool) {
    let Some(st) = app.try_state::<NewsState>() else { return };
    let stale = st.inner.lock().map(|mut g| { load(app, &mut g); force && now() - g.fetched > 120_000 || now() - g.fetched > REFRESH_MS }).unwrap_or(false);
    if !stale { return; }
    let Some(client) = crate::md::client(20) else { return };
    let mut all: Vec<Event> = vec![];
    let mut body0 = String::new();
    let mut err = String::new();
    for (i, url) in FEEDS.iter().enumerate() {
        match client.get(*url).send().await {
            Ok(r) if (200..300).contains(&r.status().as_u16()) => match r.text().await {
                Ok(t) => match parse_feed(&t) { Ok(mut ev) => { if i == 0 { body0 = t; } all.append(&mut ev); } Err(e) => if i == 0 { err = e; } },
                Err(e) => if i == 0 { err = e.to_string(); },
            },
            // the next week's list appears only late in the week: its absence is no error
            Ok(r) => if i == 0 { err = format!("HTTP {}", r.status().as_u16()); },
            Err(e) => if i == 0 { err = e.to_string(); },
        }
    }
    let Ok(mut g) = st.inner.lock() else { return };
    g.fetched = now();
    if all.is_empty() { g.error = if err.is_empty() { "empty".into() } else { err }; return; }
    all.sort_by_key(|e| e.at);
    all.dedup_by(|a, b| a.id == b.id);
    g.events = all;
    g.error.clear();
    if let Some(d) = dir(app) { let _ = std::fs::write(d.join("news-cache.json"), format!("{}\n{}", g.fetched, body0)); }
}

fn event_json(e: &Event, est: Option<&Estimate>) -> String {
    let est = est.map(|x| format!("{{\"long\":{},\"short\":{},\"why\":{},\"at\":{}}}", x.long, x.short, esc(&x.why), x.at)).unwrap_or_else(|| "null".into());
    format!("{{\"id\":{},\"title\":{},\"country\":{},\"at\":{},\"impact\":{},\"forecast\":{},\"previous\":{},\"est\":{est}}}",
        esc(&e.id), esc(&e.title), esc(&e.country), e.at, esc(&e.impact), esc(&e.forecast), esc(&e.previous))
}

/// The calendar (from a day ago on) with the estimates: {"fetched", "error", "busy":[ids], "events":[…]}.
#[tauri::command]
pub async fn news_list(app: AppHandle, force: Option<bool>) -> Result<String, String> {
    refresh(&app, force.unwrap_or(false)).await;
    let st = app.try_state::<NewsState>().ok_or("no state")?;
    let g = st.inner.lock().map_err(|_| "busy")?;
    let from = now() - 24 * HOUR;
    let ev: Vec<String> = g.events.iter().filter(|e| e.at >= from).map(|e| event_json(e, g.est.get(&e.id))).collect();
    let busy: Vec<String> = g.busy.iter().map(|x| esc(x)).collect();
    Ok(format!("{{\"fetched\":{},\"error\":{},\"busy\":[{}],\"events\":[{}]}}", g.fetched, esc(&g.error), busy.join(","), ev.join(",")))
}

/// The AI's estimate of one event now (the owner's button «Оценить»).
#[tauri::command]
pub async fn news_estimate(app: AppHandle, id: String) -> Result<String, String> {
    estimate(&app, &id).await.map(|e| format!("{{\"long\":{},\"short\":{},\"why\":{},\"at\":{}}}", e.long, e.short, esc(&e.why), e.at))
}

/// Market context for the AI: BTC and ETH price now and their 24 h change (from the venue's public list).
async fn context() -> String {
    let Some(client) = crate::md::client(15) else { return String::new() };
    let Ok(list) = crate::md::products(&client, Some("spot")).await else { return String::new() };
    list.iter().filter(|p| p.id == "BTC-USD" || p.id == "ETH-USD").map(|p| format!("{}: {} USD, 24h {}%",
        p.id, p.price.map(|x| x.to_string()).unwrap_or_default(), p.change_24h_pct.map(|x| x.to_string()).unwrap_or_default())).collect::<Vec<_>>().join("; ")
}

async fn estimate(app: &AppHandle, id: &str) -> Result<Estimate, String> {
    let st = app.try_state::<NewsState>().ok_or("no state")?;
    let (ev, nearby) = {
        let mut g = st.inner.lock().map_err(|_| "busy")?;
        load(app, &mut g);
        if g.busy.iter().any(|x| x == id) { return Err("news_busy".into()); }
        let ev = g.events.iter().find(|e| e.id == id).cloned().ok_or("news_unknown")?;
        // other important releases within ±3 h: they move the market together
        let nearby: Vec<String> = g.events.iter().filter(|e| e.id != ev.id && (e.at - ev.at).abs() <= 3 * HOUR && e.impact.eq_ignore_ascii_case("high"))
            .map(|e| format!("{} {} ({})", e.country, e.title, crate::ai::iso(e.at))).collect();
        g.busy.push(id.to_string());
        (ev, nearby)
    };
    let done = |st: &NewsState| { if let Ok(mut g) = st.inner.lock() { g.busy.retain(|x| x != id); } };
    let lang = crate::ai::lang(app);
    let system = format!("You are a macro analyst for a crypto trader. For one scheduled economic event you estimate the chance that \
crypto (BTC, and the market with it) moves UP (long) or DOWN (short) in the hours around the release. Think about: what the event \
is, the forecast versus the previous value, what a beat or a miss would mean for the US dollar, rates and risk assets, and how \
crypto usually reacts. Be honest: when the event rarely moves crypto, stay near 50/50. Answer ONLY with one JSON object: \
{{\"long\": <0-100>, \"short\": <0-100>, \"why\": \"<2-3 short sentences: the main reason and what result would flip it>\"}}. \
long + short = 100. Write \"why\" in this language: {}.", if lang.is_empty() { "Russian" } else { &lang });
    let user = format!("Now: {}\nEvent: {} — {}\nTime: {}\nImpact: {}\nForecast: {}\nPrevious: {}\nOther important releases within 3 h: {}\nMarket: {}",
        crate::ai::iso_now(), ev.country, ev.title, crate::ai::iso(ev.at), ev.impact, or_dash(&ev.forecast), or_dash(&ev.previous),
        if nearby.is_empty() { "none".to_string() } else { nearby.join("; ") }, context().await);
    let r = crate::ai::ask_once(app, &system, &user).await;
    done(&st);
    let (text, _) = r.map_err(|e| format!("{}: {}", e.code, e.message))?;
    let est = parse_estimate(&text, now()).ok_or_else(|| format!("news_bad_answer: {}", text.chars().take(200).collect::<String>()))?;
    if let Ok(mut g) = st.inner.lock() { g.est.insert(id.to_string(), est.clone()); }
    if let Some(d) = dir(app) {
        use std::io::Write;
        let line = format!("{{\"id\":{},\"long\":{},\"short\":{},\"why\":{},\"at\":{}}}\n", esc(id), est.long, est.short, esc(&est.why), est.at);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("news-ai.jsonl")) { let _ = f.write_all(line.as_bytes()); }
    }
    Ok(est)
}

fn or_dash(s: &str) -> &str { if s.is_empty() { "—" } else { s } }

/// Which event to estimate on its own now: High-impact USD in the next 24 h without an estimate, or in its last 2 hours
/// with an estimate older than 6 hours.
pub fn due(events: &[Event], est: &HashMap<String, Estimate>, now: i64) -> Option<String> {
    events.iter().filter(|e| e.at > now && e.at - now <= 24 * HOUR && e.country == "USD" && e.impact.eq_ignore_ascii_case("high"))
        .find(|e| match est.get(&e.id) { None => true, Some(x) => e.at - now <= 2 * HOUR && now - x.at > 6 * HOUR })
        .map(|e| e.id.clone())
}

/// Background: the calendar every hour and the automatic estimates. Runs in every venue's window process; the Kraken
/// one leaves the automatic estimates to Coinbase's when both are open (they share the files).
pub async fn run(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        refresh(&app, false).await;
        if !crate::md::kraken() {
            let next = app.try_state::<NewsState>().and_then(|st| st.inner.lock().ok().and_then(|g| due(&g.events, &g.est, now())));
            if let Some(id) = next { let _ = estimate(&app, &id).await; }
        }
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feed_estimate_due() {
        let ev = parse_feed(r#"[{"title":"CPI m/m","country":"USD","date":"2026-12-10T08:30:00-05:00","impact":"High","forecast":"0.3%","previous":"0.2%"},
            {"title":"Bank Holiday","country":"GBP","date":"2026-12-25T03:00:00-05:00","impact":"Holiday","forecast":"","previous":""},
            {"title":"ECB Press Conference","country":"EUR","date":"2026-12-11T08:45:00-05:00","impact":"High","forecast":"","previous":""}]"#).unwrap();
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].at, 1_796_909_400_000); // 2026-12-10 13:30 UTC
        assert_eq!(ev[0].forecast, "0.3%");
        let e = parse_estimate("Here: {\"long\": 35, \"short\": 65, \"why\": \"Горячий CPI укрепит доллар.\"}", 5).unwrap();
        assert_eq!((e.long, e.short, e.why.as_str(), e.at), (35, 65, "Горячий CPI укрепит доллар.", 5));
        assert_eq!(parse_estimate("{\"long\":\"60%\"}", 0).unwrap().short, 40);
        assert!(parse_estimate("no json", 0).is_none());
        let mut est = HashMap::new();
        let t = ev[0].at - 10 * HOUR;
        assert_eq!(due(&ev, &est, t), Some(ev[0].id.clone()));
        est.insert(ev[0].id.clone(), Estimate { long: 50, short: 50, why: String::new(), at: t });
        assert_eq!(due(&ev, &est, t + HOUR), None);
        assert_eq!(due(&ev, &est, ev[0].at - HOUR), Some(ev[0].id.clone())); // last 2 h, estimate 9 h old
        assert_eq!(due(&ev, &est, ev[0].at + 1), None);
    }
}
