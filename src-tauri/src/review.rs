// AI review of the strategies' active orders and positions (owner 2026-11-28, «визуальные стратегии», stage 4).
// Every `every_s` seconds (2 min by default) all active entry orders and open positions of the strategies on the DEMO
// account go to the owner's AI in one request (strategy_core::review). Modes: off; advise — the AI's decisions are only
// written down (journal, reviews file); act — allowed decisions are carried out: cancel an order whose chance is below
// 50 %, move its take-profit / stop-loss without the risk ever growing beyond the first stop. A strategy whose order
// the AI cancelled waits COOLDOWN_MS before entering that pair again. Never touches real money.
use crate::demo::{now_ms, DemoState};
use domain_types::Decimal;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::review::{self, Action, Decision, Item};
use tauri::{AppHandle, Manager, State};

const FILE: &str = "ai-review.json";
/// After the AI cancels a strategy's order, that strategy does not enter the same pair again for this long.
pub const COOLDOWN_MS: i64 = 10 * 60_000;

#[derive(Clone)]
struct Cfg { mode: String, every_s: u64 }
impl Default for Cfg { fn default() -> Cfg { Cfg { mode: "off".into(), every_s: 120 } } }

#[derive(Default)]
struct Inner {
    cfg: Option<Cfg>,
    /// first stop seen per item ("o12" / "p7"): the risk never grows beyond it
    first_sl: BTreeMap<String, Option<f64>>,
    /// (strategy id, pair) → no new entries until (ms)
    cooldown: BTreeMap<(String, String), i64>,
    last_at: i64,
    last_note: String,
    busy: bool,
}
#[derive(Default)]
pub struct ReviewState { inner: Mutex<Inner> }

fn dir(app: &AppHandle) -> Option<std::path::PathBuf> { app.path().config_dir().ok().map(|d| d.join("Tickvane")) }
fn cfg_of(app: &AppHandle, g: &mut Inner) -> Cfg {
    if g.cfg.is_none() {
        let j = dir(app).and_then(|d| std::fs::read_to_string(d.join(FILE)).ok()).and_then(|t| strategy_core::json::parse(&t).ok());
        let mut c = Cfg::default();
        if let Some(j) = j {
            if let Some(m) = j.str("mode").filter(|m| matches!(*m, "off" | "advise" | "act")) { c.mode = m.to_string(); }
            if let Some(s) = j.num("every_s") { c.every_s = (s as u64).clamp(60, 3600); }
        }
        g.cfg = Some(c);
    }
    g.cfg.clone().unwrap_or_default()
}
fn status_json(g: &Inner, c: &Cfg) -> String {
    use market_ingestion::wire::esc;
    format!("{{\"mode\":{},\"every_s\":{},\"last_at\":{},\"last_note\":{},\"busy\":{}}}", esc(&c.mode), c.every_s, g.last_at, esc(&g.last_note), g.busy)
}

/// Mode and interval of the review, its last run.
#[tauri::command]
pub fn review_get(app: AppHandle, st: State<'_, ReviewState>) -> Result<String, String> {
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    let c = cfg_of(&app, &mut g);
    Ok(status_json(&g, &c))
}

/// Set the mode (off / advise / act) and the interval (60…3600 s).
#[tauri::command]
pub fn review_set(app: AppHandle, st: State<'_, ReviewState>, mode: String, every_s: Option<u64>) -> Result<String, String> {
    if !matches!(mode.as_str(), "off" | "advise" | "act") { return Err("bad mode".into()); }
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    let mut c = cfg_of(&app, &mut g);
    c.mode = mode;
    if let Some(s) = every_s { c.every_s = s.clamp(60, 3600); }
    let d = dir(&app).ok_or("no settings folder")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(FILE), format!("{{\"mode\":\"{}\",\"every_s\":{}}}", c.mode, c.every_s)).map_err(|e| e.to_string())?;
    g.cfg = Some(c.clone());
    Ok(status_json(&g, &c))
}

/// The AI's decisions about one pair between two times (for the reports window): JSON list, oldest first.
#[tauri::command]
pub fn review_log(app: AppHandle, product: String, from: i64, to: i64) -> Result<String, String> {
    let text = dir(&app).and_then(|d| std::fs::read_to_string(d.join("reports").join("ai-reviews.jsonl")).ok()).unwrap_or_default();
    let probe = format!("\"product\":{}", market_ingestion::wire::esc(&product));
    let rows: Vec<&str> = text.lines().filter(|l| l.contains(&probe)).filter(|l| {
        strategy_core::json::parse(l).ok().and_then(|j| j.num("at")).is_some_and(|at| at as i64 >= from && at as i64 <= to)
    }).collect();
    Ok(format!("[{}]", rows.join(",")))
}

/// Is this strategy kept away from this pair after the AI cancelled its order? (ticks runtime)
pub fn cooling(app: &AppHandle, strategy: &str, product: &str, now: i64) -> bool {
    app.try_state::<ReviewState>().and_then(|st| st.inner.lock().ok().map(|g| g.cooldown.get(&(strategy.to_string(), product.to_string())).is_some_and(|t| *t > now))).unwrap_or(false)
}

fn f(d: &Decimal) -> f64 { d.to_string().parse().unwrap_or(0.0) }
fn dec(x: f64) -> Option<Decimal> { if x.is_finite() && x > 0.0 { Decimal::parse(&format!("{x:.10}")).ok() } else { None } }

pub async fn run(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(15)).await;
        let Some(st) = app.try_state::<ReviewState>() else { continue };
        let now = now_ms();
        let c = {
            let Ok(mut g) = st.inner.lock() else { continue };
            let c = cfg_of(&app, &mut g);
            g.cooldown.retain(|_, t| *t > now);
            if c.mode == "off" || g.busy || now - g.last_at < c.every_s as i64 * 1000 { continue; }
            g.busy = true;
            g.last_at = now;
            c
        };
        let note = cycle(&app, &st, &c.mode, now).await;
        if let Ok(mut g) = st.inner.lock() { g.busy = false; g.last_note = note; };
    }
}

/// One review: collect, ask, check, act (or only write down). Returns a short status line.
async fn cycle(app: &AppHandle, st: &ReviewState, mode: &str, now: i64) -> String {
    if !crate::runtime::running(app).0 { return "strategies_off".into(); }
    let Some(demo) = app.try_state::<DemoState>() else { return "no_demo".into() };
    // the strategies' entry orders and positions (spot longs and futures shorts alike)
    let mut items: Vec<Item> = match demo.engine.lock() {
        Ok(e) => {
            let mut v = vec![];
            for o in e.open_orders().iter().filter(|o| o.reason.starts_with("strategy:") && o.pos.is_none()) {
                let execution_engine::OrderKind::Limit(px) = o.kind else { continue };
                // spot long entries (the tick strategies trade spot; a futures order's side alone does not tell)
                if o.fut.is_some() || o.side != execution_engine::OrderSide::Buy { continue; }
                let (short, p, dir) = (false, f(&px), 1.0);
                let mark = e.mark(&o.product).map(|m| f(&m)).unwrap_or(p);
                v.push(Item { order: true, id: o.id, product: o.product.clone(), strategy: o.reason[9..].split(' ').next().unwrap_or("").to_string(), short,
                    entry: p, qty: f(&o.remaining()), tp: o.tp_pct.map(|t| p * (1.0 + dir * f(&t))), sl: o.sl_pct.map(|s| p * (1.0 - dir * f(&s))),
                    first_sl: None, mark, age_s: (now - o.created_ms) / 1000 });
            }
            for p in e.positions().iter().filter(|p| p.source.starts_with("strategy:")) {
                let Some(entry) = p.entry().map(|x| f(&x)) else { continue };
                let short = p.fut.as_ref().is_some_and(|x| x.short);
                v.push(Item { order: false, id: p.id, product: p.product.clone(), strategy: p.source[9..].to_string(), short, entry, qty: f(&p.qty),
                    tp: p.tp.map(|x| f(&x)), sl: p.sl.map(|x| f(&x)), first_sl: None, mark: e.mark(&p.product).map(|m| f(&m)).unwrap_or(entry), age_s: (now - p.opened_ms) / 1000 });
            }
            v
        }
        Err(_) => return "busy".into(),
    };
    if items.is_empty() { return "nothing".into(); }
    // the first stop of each item is remembered: the AI can tighten it, never widen it beyond that
    if let Ok(mut g) = st.inner.lock() {
        let keys: std::collections::BTreeSet<String> = items.iter().map(|i| i.key()).collect();
        g.first_sl.retain(|k, _| keys.contains(k));
        for it in items.iter_mut() { it.first_sl = *g.first_sl.entry(it.key()).or_insert(it.sl); }
    }
    items.truncate(40);
    let mut pairs: Vec<String> = items.iter().map(|i| i.product.clone()).collect();
    pairs.sort(); pairs.dedup();
    let market: Vec<(String, Vec<(&'static str, f64)>)> = pairs.iter().map(|p| (p.clone(), crate::scanner::snapshot(app, p).into_iter().filter_map(|(k, v)| v.map(|v| (k, v))).collect())).collect();
    let lang = crate::ai::lang(app);
    let iso = crate::ai::iso_now();
    let (text, cut) = match crate::ai::ask_once(app, &review::system_prompt(&lang), &review::user_prompt(&items, &market, &iso)).await {
        Ok(x) => x,
        Err(e) => return format!("error: {}", e.message),
    };
    let ds = review::parse(&text);
    if ds.is_empty() { return if cut { "cut".into() } else { "no_answer".into() }; }
    let mut lines = vec![];
    let (mut done, mut refused) = (0, 0);
    for d in &ds {
        let Some(it) = items.iter().find(|i| i.key() == d.key) else { continue };
        let refusal = review::refuse(it, d);
        let applied = if mode == "act" && refusal.is_none() && d.action != Action::Keep { apply(&demo, st, it, d, now) } else { None };
        // advice only: what the AI would do goes to the journal too (keep is not written)
        if mode == "advise" && d.action != Action::Keep {
            if let Ok(mut e) = demo.engine.lock() {
                e.log_note(now, "ai_review", &it.product, format!("ИИ советует: {} {} — {}{}", it.key(), what_of(&d.action), d.why, refusal.map(|r| format!(" (не по правилам: {r})")).unwrap_or_default()));
            }
        }
        if refusal.is_some() { refused += 1; }
        if applied == Some(true) { done += 1; }
        lines.push(record(it, d, mode, refusal, applied, now));
    }
    write_log(app, &lines);
    format!("{} / {} / {}", ds.len(), done, refused)
}

/// Carry out an allowed decision on the demo account; Some(true) when it was done.
fn what_of(a: &Action) -> String {
    match a { Action::Cancel => "снять".to_string(), Action::Move { tp, sl } => format!("TP {} SL {}", tp.map(|x| x.to_string()).unwrap_or("—".into()), sl.map(|x| x.to_string()).unwrap_or("—".into())), Action::Keep => "оставить".into() }
}

fn apply(demo: &DemoState, st: &ReviewState, it: &Item, d: &Decision, now: i64) -> Option<bool> {
    let mut e = demo.engine.lock().ok()?;
    let ok = match &d.action {
        Action::Keep => return None,
        Action::Cancel => {
            let r = e.cancel(it.id).is_ok();
            if r { if let Ok(mut g) = st.inner.lock() { g.cooldown.insert((it.strategy.clone(), it.product.clone()), now + COOLDOWN_MS); } }
            r
        }
        Action::Move { tp, sl } if it.order => {
            // the order keeps them as fractions of its price (the sides were checked by review::refuse)
            let pct = |x: f64| dec((x / it.entry - 1.0).abs()).map(Some);
            e.set_order_tp_sl(it.id, tp.and_then(pct), sl.and_then(pct)).is_ok()
        }
        Action::Move { tp, sl } => e.set_tp_sl(it.id, tp.and_then(dec).map(Some), sl.and_then(dec).map(Some)).is_ok(),
    };
    e.log_note(now, "ai_review", &it.product, format!("ИИ: {} {} — {}{}", it.key(), what_of(&d.action), d.why, if ok { "" } else { " (не выполнено)" }));
    Some(ok)
}

fn record(it: &Item, d: &Decision, mode: &str, refusal: Option<&str>, applied: Option<bool>, now: i64) -> String {
    use market_ingestion::wire::esc;
    let n = |x: Option<f64>| x.map(strategy_core::json::num).unwrap_or_else(|| "null".into());
    let (action, tp, sl) = match &d.action { Action::Keep => ("keep", None, None), Action::Cancel => ("cancel", None, None), Action::Move { tp, sl } => ("move", *tp, *sl) };
    format!("{{\"at\":{now},\"key\":{},\"product\":{},\"strategy\":{},\"mode\":{},\"action\":\"{action}\",\"chance\":{},\"tp\":{},\"sl\":{},\"was_tp\":{},\"was_sl\":{},\"price\":{},\"why\":{},\"refused\":{},\"done\":{}}}",
        esc(&it.key()), esc(&it.product), esc(&it.strategy), esc(mode), n(d.chance), n(tp), n(sl), n(it.tp), n(it.sl), strategy_core::json::num(it.mark), esc(&d.why),
        refusal.map(esc).unwrap_or_else(|| "null".into()), applied.map(|b| b.to_string()).unwrap_or_else(|| "null".into()))
}

fn write_log(app: &AppHandle, lines: &[String]) {
    use std::io::Write;
    let Some(d) = dir(app).map(|d| d.join("reports")) else { return };
    let _ = std::fs::create_dir_all(&d);
    if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("ai-reviews.jsonl")) {
        for l in lines { let _ = writeln!(fh, "{l}"); }
    }
}
