use domain_types::*;
use market_ingestion::*;
use std::collections::BTreeSet;

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }
fn key() -> InstrumentKey { InstrumentKey::spot("coinbase", "BTC-USD").unwrap() }
fn lv(side: Side, p: &str, s: &str) -> LevelUpdate { LevelUpdate { side, price: d(p), size: d(s) } }
fn ev(kind: BookEventKind, levels: Vec<LevelUpdate>) -> BookEvent { BookEvent { instrument: key(), kind, levels, ts_exchange: Some(1) } }

fn snapshot() -> BookEvent {
    ev(BookEventKind::Snapshot, vec![
        lv(Side::Bid, "100.00", "1"), lv(Side::Bid, "99.99", "2"), lv(Side::Bid, "99.50", "3"),
        lv(Side::Ask, "100.01", "0.5"), lv(Side::Ask, "100.02", "1.5"), lv(Side::Ask, "101.00", "10"),
    ])
}

#[test]
fn book_from_snapshot_and_updates() {
    let mut b = OrderBook::new();
    b.apply(&ev(BookEventKind::Update, vec![lv(Side::Bid, "1", "1")]));
    assert_eq!(b.integrity(), Integrity::OutOfSync("update before snapshot"));
    b.apply(&snapshot());
    assert!(b.is_synced());
    b.apply(&ev(BookEventKind::Update, vec![lv(Side::Ask, "100.01", "0"), lv(Side::Bid, "100.00", "4")]));
    let v = b.view(20, None);
    assert_eq!(v.bids[0], Level { price: d("100.00"), size: d("4"), cumulative: d("4") });
    assert_eq!(v.asks[0].price, d("100.02"), "level with size 0 removed");
    assert_eq!(v.bids.last().unwrap().cumulative, d("9"));
    assert_eq!(v.spread, Some(d("0.02")));
    assert_eq!(v.mid, Some(d("100.010")));
    // imbalance = (9 - 11.5) / 20.5 = -0.12195...
    assert_eq!(v.imbalance, Some(d("-0.1220")));
}

#[test]
fn depth_limit_and_price_step_grouping() {
    let mut b = OrderBook::new();
    b.apply(&snapshot());
    let v = b.view(2, None);
    assert_eq!((v.bids.len(), v.asks.len()), (2, 2));
    let g = b.view(20, Some(d("1")));
    // bids grouped down: 100.00 → 100; 99.99, 99.50 → 99
    assert_eq!(g.bids.iter().map(|l| (l.price.to_string(), l.size.to_string())).collect::<Vec<_>>(), [("100.00".to_string(), "1".to_string()), ("99.00".to_string(), "5".to_string())]);
    // asks grouped up: 100.01, 100.02 → 101; 101.00 → 101
    assert_eq!(g.asks.len(), 1);
    assert_eq!(g.asks[0].size, d("12.0"));
    assert_eq!(clusters(&g, d("10")), vec![(Side::Ask, d("101.00"), d("12.0"))]);
}

#[test]
fn crossed_or_invalid_data_marks_out_of_sync_until_snapshot() {
    let mut b = OrderBook::new();
    b.apply(&snapshot());
    b.apply(&ev(BookEventKind::Update, vec![lv(Side::Bid, "100.05", "1")]));
    assert_eq!(b.integrity(), Integrity::OutOfSync("crossed book"));
    let before = b.updates_applied;
    b.apply(&ev(BookEventKind::Update, vec![lv(Side::Bid, "90", "1")]));
    assert_eq!(b.updates_applied, before, "updates ignored while out of sync");
    b.apply(&snapshot());
    assert!(b.is_synced());
    b.apply(&ev(BookEventKind::Update, vec![lv(Side::Bid, "90", "-1")]));
    assert_eq!(b.integrity(), Integrity::OutOfSync("invalid level"));
}

const MIN: i128 = 60_000_000_000;
fn tr(id: &str, ts: i128, p: &str, s: &str) -> TradeEvent {
    TradeEvent { instrument: key(), trade_id: id.into(), price: d(p), size: d(s), reported_side: None, ts_exchange: ts }
}

#[test]
fn one_minute_candles_from_trades() {
    let mut a = CandleAggregator::new(key(), MIN);
    a.push(&tr("1", 0, "100", "1"));
    a.push(&tr("2", 10 * 1_000_000_000, "105", "0.5"));
    a.push(&tr("3", 59 * 1_000_000_000, "99", "2"));
    a.push(&tr("2", 20 * 1_000_000_000, "105", "0.5")); // duplicate id (re-sent snapshot)
    let c = a.current().unwrap();
    assert_eq!((c.open, c.high, c.low, c.close, c.volume, c.trades, c.complete), (d("100"), d("105"), d("99"), d("99"), d("3.5"), 3, false));
    a.push(&tr("4", MIN + 1, "101", "1"));
    assert_eq!(a.completed().len(), 1);
    assert!(a.completed()[0].complete);
    a.push(&tr("5", 30 * 1_000_000_000, "1", "1")); // late trade for a closed bar
    assert_eq!(a.stats, AggregatorStats { duplicates: 1, late: 1 });
    assert_eq!(a.completed()[0].low, d("99"), "closed bar not rewritten");
    a.advance_time(2 * MIN);
    assert_eq!(a.completed().len(), 2, "bar closes on time even without a new trade");
    assert!(a.current().is_none());
    // a trade of the minute the clock just closed arrives late: it joins that candle, no second bar at the same time
    a.push(&tr("6", MIN + 50 * 1_000_000_000, "103", "2"));
    assert!(a.current().is_none());
    assert_eq!(a.completed().len(), 2);
    let c = &a.completed()[1];
    assert_eq!((c.start, c.high, c.close, c.volume, c.trades), (MIN, d("103"), d("103"), d("3"), 2));
    a.push(&tr("7", 2 * MIN + 1, "104", "1"));
    let starts: Vec<i128> = a.completed().iter().chain(a.current()).map(|c| c.start).collect();
    assert_eq!(starts, [0, MIN, 2 * MIN]);
}

#[test]
fn negative_timestamps_bucket_correctly() {
    let mut a = CandleAggregator::new(key(), MIN);
    a.push(&tr("x", -1, "1", "1"));
    assert_eq!(a.current().unwrap().start, -MIN);
}

#[test]
fn n_trade_bars() {
    let mut n = NTradeBars::new(3);
    for (i, p) in ["10", "12", "9", "11", "11"].iter().enumerate() { n.push(&tr(&i.to_string(), i as i128, p, "1")); }
    n.push(&tr("0", 9, "50", "1")); // duplicate ignored
    assert_eq!(n.completed().len(), 1);
    let b = &n.completed()[0];
    assert_eq!((b.open, b.high, b.low, b.close, b.trades), (d("10"), d("12"), d("9"), d("9"), 3));
    assert_eq!(n.current().unwrap().trades, 2);
}

#[test]
fn sequence_gaps_and_freshness() {
    let mut s = SeqTracker::default();
    assert_eq!(s.observe(5), SeqCheck::First);
    assert_eq!(s.observe(6), SeqCheck::InOrder);
    assert_eq!(s.observe(9), SeqCheck::Gap { missed: 2 });
    assert_eq!(s.observe(8), SeqCheck::Stale);
    assert_eq!(s.observe(9), SeqCheck::Stale);
    s.reset();
    assert_eq!(s.observe(0), SeqCheck::First);
    assert_eq!(freshness(None, 10, 5000), Freshness::NoData);
    assert_eq!(freshness(Some(0), 5000, 5000), Freshness::Fresh { age_ms: 5000 });
    assert_eq!(freshness(Some(0), 5001, 5000), Freshness::Stale { age_ms: 5001 });
}

#[test]
fn subscriptions_coalesce_and_prioritize() {
    let mut m = SubscriptionManager::new(2);
    let chart = m.subscribe("coinbase:spot:BTC-USD", StreamKind::Trades, Priority::High);
    let _tape = m.subscribe("coinbase:spot:BTC-USD", StreamKind::Trades, Priority::Normal);
    let _book = m.subscribe("coinbase:spot:BTC-USD", StreamKind::Level2, Priority::High);
    let watch = m.subscribe("coinbase:spot:ETH-USD", StreamKind::Trades, Priority::Low);
    let k = |i: &str, s| (i.to_string(), s);
    assert_eq!(m.viewers(&k("coinbase:spot:BTC-USD", StreamKind::Trades)), 2);
    let want = m.desired();
    assert_eq!(want.len(), 2, "one socket subscription per stream, capped");
    assert!(!want.contains(&k("coinbase:spot:ETH-USD", StreamKind::Trades)), "low priority dropped first");
    let open: BTreeSet<_> = [k("coinbase:spot:ETH-USD", StreamKind::Trades)].into();
    let (sub, unsub) = m.diff(&open);
    assert_eq!(sub.len(), 2);
    assert_eq!(unsub, vec![k("coinbase:spot:ETH-USD", StreamKind::Trades)]);
    m.unsubscribe(chart);
    m.unsubscribe(watch);
    assert!(m.desired().contains(&k("coinbase:spot:BTC-USD", StreamKind::Trades)), "still one viewer left");
}

#[test]
fn n_trade_bars_have_stable_ids_and_drop_a_cut_first_bar() {
    let mut s = MarketSession::new(key(), 60_000_000_000);
    let trades: Vec<TradeEvent> = (0..25).map(|i| tr(&format!("k{i}"), i as i128 * 1_000_000, &format!("{}", 100 + (i % 7)), "1")).collect();
    s.on_trades(&trades, 0);
    let bars = s.tick_bars(10);
    let b0 = K_BASE / 10;
    assert_eq!(bars.iter().map(|b| (b.id, b.trades, b.complete)).collect::<Vec<_>>(), vec![(b0, 10, true), (b0 + 1, 10, true), (b0 + 2, 5, false)]);
    assert_eq!((bars[0].open, bars[0].high, bars[0].low, bars[0].close), (d("100"), d("106"), d("100"), d("102")));
    // duplicates do not count
    s.on_trades(&trades[..5], 0);
    assert_eq!(s.tick_bars(10).last().unwrap().trades, 5);
    // fill past the ring: the oldest (cut) bar disappears, ids keep counting
    let more: Vec<TradeEvent> = (25..(TICK_RING as i32 + 31)).map(|i| tr(&format!("k{i}"), i as i128, "100", "1")).collect();
    s.on_trades(&more, 0);
    let bars = s.tick_bars(10);
    assert!(bars[0].complete, "first bar is never a partial left-over");
    assert_eq!(bars.last().unwrap().id, b0 + (TICK_RING as u64 + 30) / 10);
    let pts = s.tick_points(3);
    let r = K_BASE + TICK_RING as u64;
    assert_eq!(pts.iter().map(|p| p.k).collect::<Vec<_>>(), vec![r + 28, r + 29, r + 30]);
}

#[test]
fn tick_history_goes_in_front_of_live_trades() {
    let mut s = MarketSession::new(key(), 60_000_000_000);
    let ms = 1_000_000i128;
    s.on_trades(&[tr("10", 100 * ms, "100", "1"), tr("11", 101 * ms, "101", "1")], 0);
    let rev = s.tick_rev();
    // history overlaps the live part (ids 10, 11 and a newer 12 are ignored), comes in any order
    let hist = vec![tr("9", 100 * ms, "99", "1"), tr("12", 102 * ms, "1", "1"), tr("7", 90 * ms, "98", "2"), tr("8", 95 * ms, "97", "1"), tr("10", 100 * ms, "100", "1"), tr("7", 90 * ms, "98", "2")];
    let rec: std::collections::HashSet<String> = ["7".to_string()].into_iter().collect();
    assert_eq!(s.add_history(hist, &rec), 3);
    assert_ne!(s.tick_rev(), rev);
    let pts = s.tick_points(10);
    assert_eq!(pts.iter().map(|p| p.k).collect::<Vec<_>>(), vec![K_BASE - 3, K_BASE - 2, K_BASE - 1, K_BASE, K_BASE + 1]);
    assert_eq!(pts.iter().map(|p| p.price).collect::<Vec<_>>(), vec![d("98"), d("97"), d("99"), d("100"), d("101")]);
    // tick rule: 98 → 97 down (sell), 97 → 99 up (buy)
    assert_eq!(pts.iter().take(3).map(|p| p.aggressor).collect::<Vec<_>>(), vec![None, Some(Side::Ask), Some(Side::Bid)]);
    let h = s.tick_hist();
    assert_eq!((h.rec, h.rest), (1, 2));
    // bars keep the live grouping: the first live trade starts a bar
    let bars = s.tick_bars(2);
    assert_eq!(bars.last().unwrap().id, K_BASE / 2);
    // nothing older than what is there: no change
    assert_eq!(s.add_history(vec![tr("10", 100 * ms, "100", "1")], &rec), 0);
}

#[test]
fn trade_aggressor_is_inferred_from_book_then_tick_rule() {
    let mut s = MarketSession::new(key(), 60_000_000_000);
    s.on_book(&ev(BookEventKind::Snapshot, vec![lv(Side::Bid, "100", "1"), lv(Side::Ask, "101", "1")]), 0);
    let t = |id: &str, p: &str, rep: Option<Side>| { let mut x = tr(id, 1, p, "2"); x.reported_side = rep; x };
    let batch = vec![
        t("a", "101", Some(Side::Bid)),   // at ask → buyer; reported agrees
        t("b", "100", Some(Side::Bid)),   // at bid → seller; reported disagrees
        t("c", "100.5", None),            // inside spread, up from 100 → buyer
        t("d", "100.5", None),            // same price → previous side
        t("e", "99", None),               // through the bid → seller
    ];
    s.on_trades(&batch, 0);
    let a: Vec<Option<Side>> = s.tick_points(10).iter().map(|p| p.aggressor).collect();
    assert_eq!(a, vec![Some(Side::Bid), Some(Side::Ask), Some(Side::Bid), Some(Side::Bid), Some(Side::Ask)]);
    assert_eq!((s.side_check.equal, s.side_check.compared), (1, 2));
    assert_eq!(s.tick_points(10)[0].size, d("2"));
}

#[test]
fn nice_steps_and_deep_profile() {
    use market_ingestion::book::nice_step;
    assert_eq!(nice_step(&d("3.05")).to_string(), "5");
    assert_eq!(nice_step(&d("0.0011")).to_string(), "0.002");
    assert_eq!(nice_step(&d("2.2")).to_string(), "2.5");
    assert_eq!(nice_step(&d("100")).to_string(), "100");
    let mut s = MarketSession::new(key(), 60_000_000_000);
    // bids 100.00 down to 95.00 every 0.01, asks 100.01 up to 105.01
    let mut lv_ = vec![];
    for i in 0..500 { lv_.push(lv(Side::Bid, &format!("{:.2}", 100.0 - i as f64 * 0.01), "1")); lv_.push(lv(Side::Ask, &format!("{:.2}", 100.01 + i as f64 * 0.01), "1")); }
    s.on_book(&ev(BookEventKind::Snapshot, lv_), 0);
    let (step, v) = s.depth_profile(15, 31).unwrap(); // ±1.500075 around mid 100.005 / 31 = 0.0484 → step 0.05
    assert_eq!(step.to_string(), "0.05");
    assert!(v.bids.len() >= 29 && v.bids.len() <= 31, "{}", v.bids.len());
    assert!(v.bids.iter().all(|l| l.price >= d("98.5")));
    assert_eq!(v.bids[1].size, d("5"), "five 0.01 levels per 0.05 bucket");
    let snap = s.snapshot_with_step(100, None, 0, 1000, 10);
    assert_eq!(snap.book.bids.len(), 100);
    assert_eq!(snap.book.imbalance, s.snapshot_with_step(20, None, 0, 1000, 10).book.imbalance, "imbalance stays top-20");
    let j = market_ingestion::wire::with_depth("{\"v\":1}".into(), &s);
    assert!(j.starts_with("{\"v\":1,\"depth\":{\"step\":\"0.01\",\"bids\":[[") && j.ends_with("]]}}"), "{}", &j[..60]);
}

fn cdl(start_s: i64, interval_s: i64, o: &str, h: &str, l: &str, c: &str, v: &str) -> Candle {
    Candle { instrument: key(), start: start_s as i128 * 1_000_000_000, interval_ns: interval_s as i128 * 1_000_000_000, open: d(o), high: d(h), low: d(l), close: d(c), volume: d(v), trades: 1, complete: true }
}

#[test]
fn longer_intervals_regroup_and_take_live_minutes_after_the_fetch() {
    use market_ingestion::bars::regroup;
    // two 6h candles → one 12h candle (UTC aligned); the last bucket is still open
    let six = vec![cdl(0, 21_600, "10", "12", "9", "11", "1"), cdl(21_600, 21_600, "11", "15", "10", "14", "2"), cdl(43_200, 21_600, "14", "14", "13", "13", "1")];
    let g = regroup(&six, 43_200 * 1_000_000_000);
    assert_eq!(g.len(), 2);
    assert_eq!((g[0].open, g[0].high, g[0].low, g[0].close, g[0].volume, g[0].complete), (d("10"), d("15"), d("9"), d("14"), d("3"), true));
    assert!(!g[1].complete);

    let mut s = MarketSession::new(key(), 60_000_000_000);
    // venue 1h history up to the bucket starting at 3600 (fetched at 4200 s)
    s.load_tf_history(3_600, vec![cdl(0, 3_600, "100", "110", "95", "105", "10"), cdl(3_600, 3_600, "105", "106", "104", "105", "1")], 4_200_000);
    assert_eq!(s.tf_loaded(), Some((3_600, 4_200_000)));
    // live minutes: one before the fetch (ignored), one after in the same hour, one in the next hour
    s.load_history(vec![cdl(4_140, 60, "1", "1000", "1", "1", "99"), cdl(4_200, 60, "105", "120", "104", "118", "2"), cdl(7_200, 60, "118", "119", "117", "117", "1")]);
    let c = s.candles_tf(3_600);
    assert_eq!(c.len(), 3);
    assert_eq!((c[1].high, c[1].close, c[1].volume), (d("120"), d("118"), d("3")), "minute after the fetch updates the open hour; the one before is ignored");
    assert_eq!((c[2].start, c[2].open, c[2].complete), (7_200 * 1_000_000_000, d("118"), false));
    assert!(c[0].complete && c[1].complete);
    // no venue history for 5m: the minutes are regrouped
    assert_eq!(s.candles_tf(300).len(), 3);
    use market_ingestion::wire::ChartMode;
    assert_eq!(ChartMode::parse("candles:14400"), Some(ChartMode::CandlesTf(14_400)));
    assert_eq!(ChartMode::parse("candles:123"), None);
    assert_eq!(ChartMode::CandlesTf(43_200).as_str(), "candles:43200");
}
