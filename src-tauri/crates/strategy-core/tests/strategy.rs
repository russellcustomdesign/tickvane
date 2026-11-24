use domain_types::{BookEvent, BookEventKind, Decimal, InstrumentKey, LevelUpdate, Side, TradeEvent};
use market_ingestion::replay::ReplayEvent;
use strategy_core::features::Features;
use strategy_core::schema::{BookSide, Feature};
use strategy_core::{json, Backtest, Candle, Strategy};

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }

const IMB: &str = r#"{"v":1,"id":"imbalance","name":"Имбаланс стакана","author":"manual","description":"Покупатели \"давят\"\nв стакане",
 "entry":{"mode":"all","conds":[{"f":"book_imbalance","levels":5,"op":">","value":40}]},
 "exit":{"mode":"any","conds":[]},"size_quote":"100","tp_pct":0.5,"sl_pct":0.5,"max_positions":1,"cooldown_s":10}"#;

#[test]
fn strategy_round_trips_and_rejects_mistakes() {
    let s = Strategy::parse(IMB).unwrap();
    assert_eq!((s.name.as_str(), s.entry.conds.len(), s.tp_pct, s.max_positions), ("Имбаланс стакана", 1, Some(0.5), 1));
    assert!(s.needs_book() && !s.needs_ticks());
    assert_eq!(s.description, "Покупатели \"давят\"\nв стакане");
    let again = Strategy::parse(&s.to_json()).unwrap();
    assert_eq!(again, s);
    assert!(json::parse(&s.to_json()).is_ok());
    for (bad, why) in [
        (r#"{"id":"x","entry":{"conds":[]}}"#, "entry: add at least one condition"),
        (r#"{"id":"x y","entry":{"conds":[{"f":"rsi","op":">","value":1}]}}"#, "id:"),
        (r#"{"id":"x","entry":{"conds":[{"f":"magic","op":">","value":1}]}}"#, "unknown feature: magic"),
        (r#"{"id":"x","entry":{"conds":[{"f":"sma_cross","fast":30,"slow":10,"op":"cross_up","value":0}]}}"#, "fast must be smaller"),
        (r#"{"id":"x","entry":{"conds":[{"f":"rsi","op":"=","value":1}]}}"#, "unknown comparison"),
        (r#"{"id":"x","size_quote":"-5","entry":{"conds":[{"f":"rsi","op":">","value":1}]}}"#, "size_quote must be above 0"),
    ] {
        let e = Strategy::parse(bad).unwrap_err();
        assert!(e.contains(why), "{bad} → {e}");
    }
    let h = Strategy::parse(r#"{"id":"x","hours":{"from":22,"to":2},"entry":{"conds":[{"f":"rsi","op":">","value":1}]}}"#).unwrap();
    assert!(h.hour_ok(23 * 3_600_000, 0) && h.hour_ok(3_600_000, 0) && !h.hour_ok(12 * 3_600_000, 0));
}

#[test]
fn features_from_trades_and_book() {
    let mut f = Features::new(3600, 60, 1, [0.0, 1.0]);
    // a quiet hour: one small trade every 10 s, then a burst
    let mut t = 0i64;
    let mut p = 100.0;
    for _ in 0..360 { t += 10_000; p += 0.01; f.on_trade(t, p, 0.1); }
    let quiet = f.value(&Feature::VolumeRatio { w: 60, base: 3000 }, t).unwrap();
    assert!((quiet - 1.0).abs() < 0.2, "{quiet}");
    for i in 0..30 { f.on_trade(t + 1000 + i * 100, p, 1.0); }
    t += 4000;
    assert!(f.value(&Feature::VolumeRatio { w: 60, base: 3000 }, t).unwrap() > 10.0);
    assert!(f.value(&Feature::Rsi { n: 14 }, t).unwrap() > 90.0, "steady rise");
    assert!(f.value(&Feature::PriceChange { w: 600 }, t).unwrap() > 0.0);
    assert_eq!(f.value(&Feature::TradeCount { w: 10 }, t), Some(31.0), "the burst + the last quiet trade");
    assert!(f.value(&Feature::BookImbalance { levels: 5 }, t).is_none(), "no book yet");
    f.on_book(t, vec![(103.59, 10.0), (103.58, 10.0)], vec![(103.61, 1.0), (103.62, 50.0), (103.63, 1.0), (103.64, 1.0)]);
    let imb = f.value(&Feature::BookImbalance { levels: 2 }, t).unwrap();
    assert!((imb - (20.0 - 51.0) / 71.0 * 100.0).abs() < 1e-9);
    assert!(f.value(&Feature::Wall { side: BookSide::Ask, range_pct: 1.0 }, t).unwrap() >= 50.0);
    // the 50 ask wall is eaten down to 5
    f.on_book(t + 2000, vec![(103.59, 10.0)], vec![(103.62, 5.0), (103.63, 1.0)]);
    let eaten = f.value(&Feature::WallEaten { side: BookSide::Ask, range_pct: 1.0, w: 30 }, t + 2000).unwrap();
    assert!((eaten - 90.0).abs() < 1e-9, "{eaten}");
}

fn key() -> InstrumentKey { InstrumentKey::spot("coinbase", "BTC-USD").unwrap() }
fn book(ts: i64, bid: &str, ask: &str, bid_size: &str) -> ReplayEvent {
    let lv = |side, p: &str, s: &str| LevelUpdate { side, price: d(p), size: d(s) };
    ReplayEvent::Book { ts_ms: ts, event: BookEvent { instrument: key(), kind: BookEventKind::Snapshot,
        levels: vec![lv(Side::Bid, bid, bid_size), lv(Side::Ask, ask, "1")], ts_exchange: Some(ts as i128 * 1_000_000) } }
}
fn trade(ts: i64, id: u32, p: &str) -> ReplayEvent {
    ReplayEvent::Trade { ts_ms: ts, trade: TradeEvent { instrument: key(), trade_id: id.to_string(), price: d(p), size: d("0.01"), reported_side: None, ts_exchange: ts as i128 * 1_000_000 } }
}

#[test]
fn tick_backtest_enters_on_imbalance_and_takes_profit() {
    // TP must cover the round-trip taker fees (0.9 % + 0.9 %): 0.5 % would close at a loss
    let s = Strategy::parse(&IMB.replace("\"tp_pct\":0.5", "\"tp_pct\":3")).unwrap();
    let mut b = Backtest::new(s, "BTC-USD", d("0.00000001"), d("0.01"), 0, true, 60);
    // balanced book: no signal
    b.on_event(book(1_000, "100.00", "100.01", "1"));
    b.on_event(trade(1_500, 1, "100.00"));
    // bids pile up (imbalance ~ +82 %): buy at the ask 100.01
    b.on_event(book(2_000, "100.00", "100.01", "10"));
    b.on_event(trade(2_500, 2, "100.01"));
    // the price runs up through TP (100.01 × 1.03 ≈ 103.01)
    b.on_event(book(3_000, "103.50", "103.51", "10"));
    b.on_event(trade(3_500, 3, "103.50"));
    let out = b.finish();
    let j = json::parse(&out).unwrap();
    assert_eq!(j.num("trades"), Some(1.0), "{out}");
    assert_eq!(j.num("wins"), Some(1.0), "{out}");
    let t = &j.arr("list")[0];
    assert_eq!(t.str("reason"), Some("tp"));
    assert!(t.num("pnl").unwrap() > 0.0 && j.num("net").unwrap() > 0.0);
    assert!(j.arr("missing").is_empty());
}

#[test]
fn candle_backtest_breakout_stop_first_and_reports_missing_book_data() {
    let s = Strategy::parse(r#"{"id":"breakout","entry":{"mode":"all","conds":[{"f":"break_high","w":1800,"op":">","value":0}]},
        "size_quote":"100","tp_pct":2,"sl_pct":1,"max_positions":1,"cooldown_s":0}"#).unwrap();
    let mut b = Backtest::new(s, "ETH-USD", d("0.0001"), d("0.01"), 0, false, 300);
    let c = |i: i64, o: &str, h: &str, l: &str, cl: &str| Candle { start_ms: i * 300_000, len_ms: 300_000, open: d(o), high: d(h), low: d(l), close: d(cl), volume: d("10") };
    for i in 0..8 { b.on_candle(&c(i, "100", "101", "99", "100")); }
    b.on_candle(&c(8, "100", "103", "100", "102.5"));    // breaks the 101 high → buy at 102.5, TP 104.55, SL 101.475
    b.on_candle(&c(9, "102.5", "105", "101", "103"));     // both touched: stop first (conservative)
    let j = json::parse(&b.finish()).unwrap();
    assert_eq!(j.num("trades"), Some(1.0));
    assert_eq!(j.arr("list")[0].str("reason"), Some("sl"));
    assert!(j.num("net").unwrap() < 0.0);
    // the simulation chart gets the candles (start in s, o, h, l, c)
    assert_eq!(j.arr("bars").len(), 10);
    assert_eq!(j.num("bar_s"), Some(300.0));

    let book_strat = Strategy::parse(IMB).unwrap();
    let b2 = Backtest::new(book_strat, "ETH-USD", d("0.0001"), d("0.01"), 0, false, 300);
    assert_eq!(b2.missing_data(), ["book"]);
}

#[test]
fn entry_order_plan_round_trips_and_keeps_orders_at_least_5_minutes() {
    let base = r#"{"id":"p","entry":{"mode":"all","conds":[{"f":"price","tf":300,"out":"close","op":"<","value":30}]}"#;
    let s = Strategy::parse(&format!("{base}}}")).unwrap();
    assert_eq!(s.order, strategy_core::schema::OrderPlan::default());
    let s = Strategy::parse(&format!(r#"{base},"order":{{"type":"cloud","offset_pct":2,"trigger_pct":0.5,"ttl_min":60,"cancel_on_lost":false,"max_live":3}}}}"#)).unwrap();
    assert_eq!((s.order.kind, s.order.ttl_min, s.order.cancel_on_lost, s.order.max_live), (strategy_core::schema::EntryType::Cloud, 60, false, 3));
    assert_eq!(Strategy::parse(&s.to_json()).unwrap().order, s.order);
    assert!(Strategy::parse(&format!(r#"{base},"order":{{"type":"limit","ttl_min":2}}}}"#)).is_err(), "less than 5 minutes");
    assert!(Strategy::parse(&format!(r#"{base},"order":{{"type":"stop"}}}}"#)).is_err());
}

fn falling(n: i64) -> Vec<strategy_core::backtest::Candle> {
    (0..n).map(|i| {
        let o = 60_000.0 * (1.0f64 - 0.004).powi(i as i32);
        let c = o * 0.996;
        let dd = |x: f64| domain_types::Decimal::parse(&format!("{x:.2}")).unwrap();
        strategy_core::backtest::Candle { start_ms: 1_700_000_000_000 + i * 300_000, len_ms: 300_000, open: dd(o), high: dd(o * 1.0005), low: dd(c * 0.9995), close: dd(c), volume: dd(10.0) }
    }).collect()
}

#[test]
fn futures_backtest_trades_shorts_with_contract_fees_and_spot_never_shorts() {
    use strategy_core::backtest::{Backtest, FuturesSpec};
    let txt = |side: &str| format!(r#"{{"id":"s","side":"{side}","entry":{{"mode":"all","conds":[{{"f":"price","tf":300,"out":"close","op":">","value":0}}]}},"size_quote":"50","tp_pct":1,"sl_pct":2,"max_positions":1,"cooldown_s":0}}"#);
    let c = falling(60);
    let run = |side: &str, fut: bool| {
        let s = Strategy::parse(&txt(side)).unwrap();
        let mut b = Backtest::new(s, "BIP-20DEC30-CDE", d("1"), d("5"), 0, false, 300);
        if fut { b = b.with_futures(FuturesSpec::coinbase_us(0.01)); }
        for x in &c { b.on_candle(x); }
        b.into_trades()
    };
    let short = run("short", true);
    assert!(short.len() >= 10, "{}", short.len());
    assert!(short.iter().all(|t| t.short && t.reason == "tp" && t.pnl > 0.0));
    // 1 contract = 0.01 BTC ≈ $600: a side costs 0.03 % + $0.15 ≈ $0.33, so a 1 % win keeps ≈ 0.9 %
    let t = &short[0];
    assert!((t.ret_pct - 0.89).abs() < 0.05, "{}", t.ret_pct);
    assert_eq!(t.qty, "0.01");
    let long = run("long", true);
    assert!(long.iter().all(|t| !t.short && t.reason == "sl" && t.pnl < 0.0));
    assert!(run("short", false).is_empty(), "no shorts on spot");
    // the round trip on futures is ~0.1 %, on spot 1.8 %
    let spot_long = run("long", false);
    assert!(spot_long.iter().all(|t| t.ret_pct < -3.5), "{:?}", spot_long.iter().map(|t| t.ret_pct).collect::<Vec<_>>());
}

#[test]
fn side_round_trips_and_defaults_to_long() {
    let s = Strategy::parse(r#"{"id":"x","entry":{"mode":"all","conds":[{"f":"price","tf":300,"out":"close","op":">","value":70}]}}"#).unwrap();
    assert!(!s.short);
    let s = Strategy::parse(r#"{"id":"x","side":"short","entry":{"mode":"all","conds":[{"f":"price","tf":300,"out":"close","op":">","value":70}]}}"#).unwrap();
    assert!(s.short && Strategy::parse(&s.to_json()).unwrap().short);
    assert!(Strategy::parse(r#"{"id":"x","side":"up","entry":{"mode":"all","conds":[]}}"#).is_err());
}
