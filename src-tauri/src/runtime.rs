// Strategy runtime (block strategy-runtime, M2): the owner enables candle-indicator strategies (each on one pair)
// and presses Start. Each one is warmed up with Coinbase candles, then gets the pair's live trades (from the window's
// feed or the background watch) and decides once per second.
//   mode "trade":  trades on the demo account with its own positions (source "strategy:<id>"): entries at market,
//                  as a limit below the price, or as a cloud order (sent to the book when the price comes near).
//                  Unfilled entries are cancelled after the strategy's time, or when the signal is gone — never
//                  earlier than 5 minutes.
//   mode "signal": never trades; when its entry conditions hold and manual trading is on, a signal goes to the
//                  Alerts tab for the owner to act on by hand.
// Stop = no new entries or rule exits, waiting entry orders are cancelled; open positions keep their TP / SL.
// After a restart the runtime is stopped until the owner presses Start again.
use crate::demo::{now_ms, DemoState};
use crate::feed::FeedState;
use adapter_coinbase_public::rest;
use domain_types::{Decimal, Rounding, TradeEvent};
use execution_engine::cloud::{trigger_for, CloudRequest};
use execution_engine::{OrderKind, OrderRequest, OrderSide};
use market_ingestion::wire::esc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::indicators::Bar;
use strategy_core::schema::{EntryType, OrderPlan, MIN_ORDER_LIFE_MIN};
use strategy_core::{Action, LiveRun, Strategy};
use tauri::{AppHandle, Manager, State};

/// Candles fetched per timeframe for the warm-up (3 pages of 300 at most).
const MAX_WARMUP: usize = 900;

/// An entry order of a strategy that has not filled yet.
#[derive(Clone, Copy, PartialEq)]
enum Waiting { Order(u64), Cloud(u64) }

struct Slot { id: String, name: String, product: String, mode: String, run: Option<LiveRun>, status: String, waiting: Vec<(Waiting, i64)> }

#[derive(Default)]
pub struct RuntimeState { on: AtomicBool, manual: AtomicBool, slots: Mutex<Vec<Slot>> }

fn f(d: &Decimal) -> f64 { d.to_string().parse().unwrap_or(0.0) }
fn dec(x: f64) -> Option<Decimal> { if x.is_finite() && x > 0.0 { Decimal::parse(&format!("{x:.10}")).ok() } else { None } }

/// (runtime on, manual trading on) — tick strategies use the same Start / Stop and manual switch.
pub fn running(app: &AppHandle) -> (bool, bool) {
    app.try_state::<RuntimeState>().map(|st| (st.on.load(Ordering::SeqCst), st.manual.load(Ordering::SeqCst))).unwrap_or((false, false))
}

/// Pairs the running strategies need (the background watch subscribes to them).
pub fn pairs(app: &AppHandle) -> Vec<String> {
    let Some(st) = app.try_state::<RuntimeState>() else { return vec![] };
    if !st.on.load(Ordering::SeqCst) { return vec![]; }
    let g = st.slots.lock().ok();
    let out = g.map(|s| s.iter().map(|x| x.product.clone()).collect()).unwrap_or_default();
    out
}

/// Live trades of a pair (from the window's feed or the background watch).
pub fn on_trades(app: &AppHandle, product: &str, trades: &[TradeEvent]) {
    let Some(st) = app.try_state::<RuntimeState>() else { return };
    if !st.on.load(Ordering::SeqCst) { return; }
    let Ok(mut g) = st.slots.lock() else { return };
    for s in g.iter_mut().filter(|s| s.product == product) {
        if let Some(r) = s.run.as_mut() { for t in trades { r.on_trade((t.ts_exchange / 1_000_000) as i64, f(&t.price), f(&t.size)); } }
    }
    drop(g);
}

fn status_json(st: &RuntimeState, app: &AppHandle) -> String {
    let open = |id: &str, product: &str| -> usize {
        let Some(d) = app.try_state::<DemoState>() else { return 0 };
        let src = format!("strategy:{id}");
        let n = d.engine.lock().map(|e| e.positions().iter().filter(|p| p.product == product && p.source == src).count()).unwrap_or(0);
        n
    };
    let items: Vec<String> = st.slots.lock().map(|g| g.iter().map(|s| {
        let (sig, last, now) = s.run.as_ref().map(|r| (r.signals, r.last_signal_ms.unwrap_or(0), r.entry_now)).unwrap_or((0, 0, false));
        format!("{{\"id\":{},\"name\":{},\"product\":{},\"mode\":{},\"status\":{},\"signals\":{sig},\"last_signal\":{last},\"entry_now\":{now},\"open\":{},\"waiting\":{}}}",
            esc(&s.id), esc(&s.name), esc(&s.product), esc(&s.mode), esc(&s.status), open(&s.id, &s.product), s.waiting.len())
    }).collect()).unwrap_or_default();
    format!("{{\"on\":{},\"manual\":{},\"items\":[{}]}}", st.on.load(Ordering::SeqCst), st.manual.load(Ordering::SeqCst), items.join(","))
}

/// The enabled strategies: (id, pair, mode "trade" | "signal"). Strategies kept with the same id, pair and mode keep
/// their state. `manual`: manual trading is on (signals are only shown then).
#[tauri::command]
pub fn runtime_configure(app: AppHandle, st: State<'_, RuntimeState>, items: Vec<(String, String, String)>, manual: bool) -> Result<String, String> {
    st.manual.store(manual, Ordering::SeqCst);
    let dir = crate::strategy::dir(&app)?;
    let mut next: Vec<Slot> = vec![];
    let mut old = std::mem::take(&mut *st.slots.lock().map_err(|_| "busy".to_string())?);
    for (id, product, mode) in items.into_iter().take(20) {
        let mode = if mode == "signal" { "signal".to_string() } else { "trade".to_string() };
        if next.iter().any(|s| s.id == id && s.product == product) { continue; }
        if let Some(i) = old.iter().position(|s| s.id == id && s.product == product && s.mode == mode) { next.push(old.remove(i)); continue; }
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{id}.json"))) else { continue };
        // a strategy that no longer parses (e.g. it used a removed built-in indicator) is skipped, not fatal
        let Ok(s) = Strategy::parse(&text) else { continue };
        let status = if s.needs_book() || s.needs_ticks() { "tick_only" } else if s.inds().count() == 0 { "no_indicators" }
            // signals never trade, so they already work on futures and for shorts
            else if mode == "trade" && adapter_coinbase_public::is_futures(&product) { "futures_soon" } else if mode == "trade" && s.short { "short_needs_futures" } else { "stopped" };
        next.push(Slot { id, name: s.name.clone(), product, mode, run: None, status: status.to_string(), waiting: vec![] });
    }
    // strategies switched off: their waiting entry orders go
    let dropped: Vec<(Waiting, i64)> = old.iter().flat_map(|s| s.waiting.iter().copied()).collect();
    *st.slots.lock().map_err(|_| "busy".to_string())? = next;
    cancel_waiting(&app, &dropped, "off");
    if st.on.load(Ordering::SeqCst) { tauri::async_runtime::spawn(warm_all(app.clone())); }
    Ok(status_json(&st, &app))
}

#[tauri::command]
pub fn runtime_start(app: AppHandle, st: State<'_, RuntimeState>) -> String {
    st.on.store(true, Ordering::SeqCst);
    if let Some(d) = app.try_state::<DemoState>() { if let Ok(mut e) = d.engine.lock() { let now = now_ms(); e.set_clock(now); e.log_note(now, "algo_start", "", String::new()); d.save(&mut e); }; }
    tauri::async_runtime::spawn(warm_all(app.clone()));
    status_json(&st, &app)
}

#[tauri::command]
pub fn runtime_stop(app: AppHandle, st: State<'_, RuntimeState>) -> String {
    st.on.store(false, Ordering::SeqCst);
    let mut waiting = vec![];
    if let Ok(mut g) = st.slots.lock() {
        for s in g.iter_mut() {
            s.run = None;
            waiting.append(&mut s.waiting);
            if s.status == "running" || s.status == "warming" { s.status = "stopped".into(); }
        }
    };
    cancel_waiting(&app, &waiting, "stop");
    if let Some(d) = app.try_state::<DemoState>() { if let Ok(mut e) = d.engine.lock() { let now = now_ms(); e.set_clock(now); e.log_note(now, "algo_stop", "", String::new()); d.save(&mut e); }; }
    status_json(&st, &app)
}

#[tauri::command]
pub fn runtime_status(app: AppHandle, st: State<'_, RuntimeState>) -> String { status_json(&st, &app) }

/// For the chart: the strategy's conditions (met / missing, values now) and its indicator lines on the price scale.
#[tauri::command]
pub fn runtime_inspect(st: State<'_, RuntimeState>, id: String, product: String) -> Result<String, String> {
    let g = st.slots.lock().map_err(|_| "busy".to_string())?;
    let s = g.iter().find(|s| s.id == id && s.product == product).ok_or("not_enabled")?;
    let out = match s.run.as_ref() { Some(r) => r.inspect(300), None => return Err(s.status.clone()) };
    Ok(out)
}

fn cancel_waiting(app: &AppHandle, waiting: &[(Waiting, i64)], why: &str) {
    if waiting.is_empty() { return; }
    let Some(d) = app.try_state::<DemoState>() else { return };
    if let Ok(mut e) = d.engine.lock() {
        e.set_clock(now_ms());
        for (w, _) in waiting {
            match *w {
                Waiting::Order(id) => { if e.open_orders().iter().any(|o| o.id == id) { let _ = e.cancel(id); } }
                Waiting::Cloud(id) => { let _ = e.cancel_cloud(id, why); }
            }
        }
        d.save(&mut e);
    };
}

/// Warm up every slot that is not running yet (candles per timeframe), then mark it running.
async fn warm_all(app: AppHandle) {
    let Some(st) = app.try_state::<RuntimeState>() else { return };
    let todo: Vec<(String, String)> = st.slots.lock().map(|g| g.iter().filter(|s| s.run.is_none() && (s.status == "stopped" || s.status.starts_with("error"))).map(|s| (s.id.clone(), s.product.clone())).collect()).unwrap_or_default();
    let Ok(dir) = crate::strategy::dir(&app) else { return };
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build().ok();
    for (id, product) in todo {
        set_status(&app, &id, &product, "warming");
        let Some(strat) = std::fs::read_to_string(dir.join(format!("{id}.json"))).ok().and_then(|t| Strategy::parse(&t).ok()) else { set_status(&app, &id, &product, "error:file"); continue };
        let mut run = LiveRun::new(strat, &product);
        let mut ok = true;
        for (tf, bars) in run.warmup() {
            match fetch_candles(client.as_ref(), &product, tf, bars).await {
                Some((len_ms, candles)) => run.seed(tf, len_ms, &candles),
                None => { ok = false; break; }
            }
        }
        if !st.on.load(Ordering::SeqCst) { return; }
        if !ok { set_status(&app, &id, &product, "error:history"); continue; }
        if let Ok(mut g) = st.slots.lock() {
            if let Some(s) = g.iter_mut().find(|s| s.id == id && s.product == product) { s.run = Some(run); s.status = "running".into(); }
        };
    }
}

fn set_status(app: &AppHandle, id: &str, product: &str, status: &str) {
    let Some(st) = app.try_state::<RuntimeState>() else { return };
    if let Ok(mut g) = st.slots.lock() { if let Some(s) = g.iter_mut().find(|s| s.id == id && s.product == product) { s.status = status.to_string(); } };
}

/// Closed candles (+ the forming one) of a timeframe, oldest first; smaller venue candles when the venue has no such interval.
async fn fetch_candles(client: Option<&reqwest::Client>, product: &str, tf: u32, bars: usize) -> Option<(i64, Vec<Bar>)> {
    let client = client?;
    let (g, k) = rest::granularity_for(tf as i64)?;
    let want = (bars * k as usize).min(MAX_WARMUP);
    let mut end = now_ms() / 1000;
    let mut all: Vec<domain_types::Candle> = vec![];
    while all.len() < want {
        let n = ((want - all.len()) as u32).clamp(1, 300);
        let body = client.get(rest::candles_url(product, g, end, n)).send().await.ok()?.text().await.ok()?;
        let page = rest::parse_candles(product, g, &body, now_ms() as i128 * 1_000_000).ok()?;
        if page.is_empty() { break; }
        all.extend(page);
        end -= g.seconds() * n as i64;
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    all.sort_by_key(|c| c.start);
    all.dedup_by_key(|c| c.start);
    // only finished candles: the forming one is rebuilt from live trades
    let out = all.iter().filter(|c| c.complete).map(|c| Bar { start: (c.start / 1_000_000) as i64, o: f(&c.open), h: f(&c.high), l: f(&c.low), c: f(&c.close), v: f(&c.volume), ..Default::default() }).collect();
    Some((g.seconds() * 1000, out))
}

/// What the decision loop does for one strategy this second.
struct Todo { id: String, product: String, mode: String, name: String, action: Action, last: f64, tp: Option<Decimal>, sl: Option<Decimal>, size_quote: Decimal, plan: OrderPlan, short: bool }

/// The decision loop: once per second every running strategy decides; trading ones place orders on the demo
/// account, signal ones write a signal; waiting entry orders past their time (or without a signal) are cancelled.
pub async fn run(app: AppHandle) {
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(10)).build().ok();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        let Some(st) = app.try_state::<RuntimeState>() else { continue };
        if !st.on.load(Ordering::SeqCst) { continue; }
        let Some(demo) = app.try_state::<DemoState>() else { continue };
        let now = now_ms();
        let manual = st.manual.load(Ordering::SeqCst);
        // what the engine knows, read first (the engine lock and the slots lock are never held together)
        #[allow(clippy::type_complexity)]
        let (counts, blocked, offset, live_orders, live_clouds): (Vec<(String, String)>, bool, i32, Vec<u64>, Vec<u64>) = match demo.engine.lock() {
            Ok(e) => (e.positions().iter().filter(|p| p.source.starts_with("strategy:")).map(|p| (p.source[9..].to_string(), p.product.clone())).collect(), e.loss_blocked(now), e.risk.day_offset_min,
                e.open_orders().iter().map(|o| o.id).collect(), e.clouds().iter().map(|c| c.id).collect()),
            Err(_) => continue,
        };
        let mut todo: Vec<Todo> = vec![];
        let mut expired: Vec<(Waiting, i64)> = vec![];
        if let Ok(mut g) = st.slots.lock() {
            for s in g.iter_mut() {
                let Some(r) = s.run.as_mut() else { continue };
                // waiting entries: forget the ones that filled or went; cancel the ones past their time or without a signal
                s.waiting.retain(|(w, _)| match w { Waiting::Order(id) => live_orders.contains(id), Waiting::Cloud(id) => live_clouds.contains(id) });
                let plan = r.strat.order;
                let min_ms = MIN_ORDER_LIFE_MIN as i64 * 60_000;
                let entry_now = r.entry_now;
                let (gone, keep): (Vec<(Waiting, i64)>, Vec<(Waiting, i64)>) = std::mem::take(&mut s.waiting).into_iter().partition(|(_, at)| {
                    let age = now - at;
                    age >= plan.ttl_min as i64 * 60_000 || (plan.cancel_on_lost && !entry_now && age >= min_ms)
                });
                s.waiting = keep;
                expired.extend(gone);
                let open = counts.iter().filter(|c| c.0 == s.id && c.1 == s.product).count() + s.waiting.len();
                let signal = s.mode == "signal";
                for a in r.decide(now, if signal { 0 } else { open }, offset) {
                    if signal {
                        // signals only enter (a hint to buy by hand), and only while manual trading is on
                        if a != Action::Enter || !manual { continue; }
                    } else if a == Action::Enter && (blocked || s.waiting.len() >= plan.max_live as usize) {
                        continue;
                    }
                    todo.push(Todo { id: s.id.clone(), product: s.product.clone(), mode: s.mode.clone(), name: s.name.clone(), action: a, last: r.last_price().unwrap_or(0.0),
                        tp: pct(r.strat.tp_pct), sl: pct(r.strat.sl_pct), size_quote: r.strat.size_quote, plan, short: r.strat.short });
                    if a == Action::Enter { r.entered(now); }
                }
            }
        };
        cancel_waiting(&app, &expired, "time");
        for t in todo {
            let src = format!("strategy:{}", t.id);
            if t.mode == "signal" {
                if let Ok(mut e) = demo.engine.lock() {
                    e.set_clock(now);
                    let px = dec(t.last).map(|p| p.normalize().to_string()).unwrap_or_default();
                    // ▲ = buy (long), ▼ = sell (short)
                    e.log_note(now, "signal", &t.product, format!("{} {} · {px}", if t.short { "▼" } else { "▲" }, if t.name.is_empty() { &t.id } else { &t.name }));
                    demo.save(&mut e);
                    crate::notify::send(&app, &format!("candle:{}:{}", t.id, t.product), &format!("{} {}", if t.short { "▼" } else { "▲" }, t.product), &format!("{} · {px}", if t.name.is_empty() { &t.id } else { &t.name }));
                };
                continue;
            }
            let (bi, qi) = demo.incs_of(&t.product);
            // the report keeps why it entered
            if t.action == Action::Enter { crate::reports::remember(&app, &t.id, &t.product, &format!("conditions|price={}", strategy_core::json::num(t.last)), now); }
            let placed: Option<Waiting> = match (t.action, t.plan.kind) {
                (Action::Exit, _) => {
                    let Some((_asks, bids)) = book(&app, &t.product, client.as_ref()).await else { continue };
                    let Ok(mut e) = demo.engine.lock() else { continue };
                    e.set_clock(now);
                    let ids: Vec<u64> = e.positions().iter().filter(|p| p.product == t.product && p.source == src).map(|p| p.id).collect();
                    let mut changed = false;
                    for pid in ids { changed |= e.close_position(pid, bi, qi, &bids, now, &src).is_ok(); }
                    if changed { demo.save(&mut e); }
                    None
                }
                (Action::Enter, EntryType::Market) => {
                    let Some((asks, bids)) = book(&app, &t.product, client.as_ref()).await else { continue };
                    let Ok(mut e) = demo.engine.lock() else { continue };
                    let Some(&(ask, _)) = asks.first() else { continue };
                    let Some(size) = size_for(t.size_quote, ask, bi) else { continue };
                    let mut req = OrderRequest::new(&t.product, OrderSide::Buy, OrderKind::Market, size, bi, qi);
                    (req.tp_pct, req.sl_pct, req.reason) = (t.tp, t.sl, src.clone());
                    if e.place(&req, &asks, &bids, now).is_ok() { demo.save(&mut e); }
                    None
                }
                (Action::Enter, EntryType::Limit) => {
                    let Some(px) = dec(t.last * (1.0 - t.plan.offset_pct / 100.0)) else { continue };
                    let Some((asks, bids)) = book(&app, &t.product, client.as_ref()).await else { continue };
                    let Ok(mut e) = demo.engine.lock() else { continue };
                    let Some(size) = size_for(t.size_quote, px, bi) else { continue };
                    let mut req = OrderRequest::new(&t.product, OrderSide::Buy, OrderKind::Limit(px), size, bi, qi);
                    (req.tp_pct, req.sl_pct, req.reason) = (t.tp, t.sl, src.clone());
                    let r = e.place(&req, &asks, &bids, now);
                    demo.save(&mut e);
                    // a limit that filled at once is a position: nothing waits
                    r.ok().filter(|id| e.open_orders().iter().any(|o| o.id == *id)).map(Waiting::Order)
                }
                (Action::Enter, EntryType::Cloud) => {
                    let Some(px) = dec(t.last * (1.0 - t.plan.offset_pct / 100.0)).and_then(|p| p.quantize(&qi, Rounding::Floor).ok()).filter(|p| *p > Decimal::ZERO) else { continue };
                    let Some(trigger) = dec(t.plan.trigger_pct).and_then(|k| trigger_for(OrderSide::Buy, px, k)) else { continue };
                    let Some(size) = size_for(t.size_quote, px, bi) else { continue };
                    let Ok(mut e) = demo.engine.lock() else { continue };
                    let r = CloudRequest { product: t.product.clone(), side: OrderSide::Buy, price: px, trigger, size, base_increment: bi, quote_increment: qi, tp_pct: t.tp, sl_pct: t.sl,
                        reason: src.clone(), expires_ms: Some(now + t.plan.ttl_min as i64 * 60_000) };
                    let id = e.add_cloud(&r, now).ok();
                    demo.save(&mut e);
                    id.map(Waiting::Cloud)
                }
            };
            if let Some(w) = placed {
                if let Ok(mut g) = st.slots.lock() {
                    if let Some(s) = g.iter_mut().find(|s| s.id == t.id && s.product == t.product && s.mode == t.mode) { s.waiting.push((w, now)); }
                };
            }
        }
    }
}

fn pct(x: Option<f64>) -> Option<Decimal> { x.and_then(|v| Decimal::parse(&format!("{:.6}", v / 100.0)).ok()) }

/// Base size for `quote` at `price`, rounded down to the pair's increment.
fn size_for(quote: Decimal, price: Decimal, bi: Decimal) -> Option<Decimal> {
    quote.div(&price, 18, Rounding::Floor).ok().and_then(|q| q.quantize(&bi, Rounding::Floor).ok()).filter(|s| *s > Decimal::ZERO)
}

pub(crate) type Levels = Vec<(Decimal, Decimal)>;

/// The pair's book: from the window when it is open there, otherwise the public REST book.
pub(crate) async fn book(app: &AppHandle, product: &str, client: Option<&reqwest::Client>) -> Option<(Levels, Levels)> {
    let from_window = app.try_state::<FeedState>().and_then(|feed| {
        let cur = feed.current.lock().ok()?;
        let (p, s) = cur.as_ref()?;
        if p != product || app.try_state::<DemoState>().map(|d| d.in_replay.load(Ordering::SeqCst)).unwrap_or(false) { return None; }
        let s = s.lock().ok()?;
        let out = if s.book_synced() { Some(s.book_levels(1000)) } else { None };
        out
    });
    if from_window.is_some() { return from_window; }
    let body = client?.get(rest::product_book_url(product, 500)).send().await.ok()?.text().await.ok()?;
    let (bids, asks) = rest::parse_product_book(&body).ok()?;
    Some((asks, bids))
}
