use domain_types::Decimal;
use strategy_core::indicators::{compute, meta, Bar, Kind, TfBars, KINDS};
use strategy_core::schema::{Op, Operand};
use strategy_core::{json, Backtest, Candle, Strategy};

const H: i64 = 3_600_000;
fn bar(i: i64, o: f64, h: f64, l: f64, c: f64, v: f64) -> Bar { Bar { start: i * 60_000, o, h, l, c, v, ..Default::default() } }
fn trend(n: usize, step: f64) -> Vec<Bar> { (0..n).map(|i| { let c = 100.0 + i as f64 * step; bar(i as i64, c - step, c + 0.5, c - step - 0.5, c, 10.0) }).collect() }
fn last(k: Kind, p: [f64; 4], out: usize, b: &[Bar]) -> f64 { *compute(k, &p, out, b).last().unwrap() }
fn p(id: &str) -> [f64; 4] { let mut x = [0.0; 4]; for (i, (_, d)) in meta(id).unwrap().params.iter().enumerate() { x[i] = *d; } x }
fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }

#[test]
fn every_indicator_has_meta_and_runs_without_panics() {
    let b = trend(400, 0.3);
    for m in KINDS {
        let mut pp = [0.0; 4];
        for (i, (_, def)) in m.params.iter().enumerate() { pp[i] = *def; }
        for o in 0..m.outs.len() { assert_eq!(compute(m.kind, &pp, o, &b).len(), b.len(), "{}", m.id); }
    }
    assert_eq!(KINDS.len(), 36);
}

#[test]
fn trend_indicators_on_a_steady_rise() {
    let b = trend(300, 0.5);
    assert!((last(Kind::Sma, [3.0, 0.0, 0.0, 0.0], 0, &b) - (b[297].c + b[298].c + b[299].c) / 3.0).abs() < 1e-9);
    assert!(last(Kind::Ema, p("ema"), 1, &b) > 0.0, "EMA slope up");
    assert!(last(Kind::Macd, p("macd"), 0, &b) > 0.0);
    assert!(last(Kind::Adx, p("adx"), 0, &b) > 40.0 && last(Kind::Adx, p("adx"), 1, &b) > last(Kind::Adx, p("adx"), 2, &b));
    assert_eq!(last(Kind::Supertrend, p("supertrend"), 1, &b), 1.0);
    assert_eq!(last(Kind::Psar, p("psar"), 1, &b), 1.0);
    assert_eq!(last(Kind::Ichimoku, p("ichimoku"), 4, &b), 1.0, "price above the cloud");
    assert!(last(Kind::Rsi, p("rsi"), 0, &b) > 99.0);
    assert!(last(Kind::Stoch, p("stoch"), 0, &b) > 80.0 && last(Kind::Cci, p("cci"), 0, &b) > 100.0);
    assert!(last(Kind::WillR, p("willr"), 0, &b) > -20.0 && last(Kind::Roc, p("roc"), 0, &b) > 0.0);
    assert!(last(Kind::Chop, p("chop"), 0, &b) < 50.0, "trending, not choppy");
    assert!(last(Kind::Obv, p("obv"), 0, &b) > 0.0 && last(Kind::Mfi, p("mfi"), 0, &b) > 80.0 && last(Kind::Cmf, p("cmf"), 0, &b) > 0.0);
    // a crash flips the trend followers
    let mut c = b.clone();
    for i in 0..15 { let x = 250.0 - i as f64 * 8.0; c.push(bar(300 + i, x + 8.0, x + 8.5, x - 0.5, x, 30.0)); }
    assert_eq!(last(Kind::Supertrend, p("supertrend"), 1, &c), -1.0);
    assert_eq!(last(Kind::Psar, p("psar"), 1, &c), -1.0);
}

#[test]
fn channels_bands_and_breakouts_use_known_levels() {
    let mut b: Vec<Bar> = (0..30).map(|i| bar(i, 100.0, 101.0, 99.0, 100.0, 10.0)).collect();
    // Donchian is the channel **before** the bar: a breakout bar compares with the old high
    b.push(bar(30, 100.0, 105.0, 100.0, 104.0, 50.0));
    assert_eq!(last(Kind::Donchian, p("donchian"), 0, &b), 101.0);
    let bb_w = last(Kind::Bb, p("bb"), 3, &b);
    assert!(bb_w > 0.0 && last(Kind::Bb, p("bb"), 4, &b) > 100.0, "close above the upper band: %B > 100");
    assert!(last(Kind::Atr, p("atr"), 0, &b) > 2.0 && last(Kind::Atr, p("atr"), 1, &b) > 0.0);
    assert!(last(Kind::Rvol, p("rvol"), 0, &b) > 4.0);
    assert!(last(Kind::Keltner, p("keltner"), 0, &b) > last(Kind::Keltner, p("keltner"), 2, &b));
}

#[test]
fn levels_from_previous_periods_and_sessions() {
    // two days of hourly bars: day 1 ranges 90–110 closing at 105
    let mut b: Vec<Bar> = (0..24).map(|i| Bar { start: i * H, o: 100.0, h: if i == 5 { 110.0 } else { 101.0 }, l: if i == 7 { 90.0 } else { 99.0 }, c: if i == 23 { 105.0 } else { 100.0 }, v: if i == 12 { 100.0 } else { 1.0 }, ..Default::default() }).collect();
    b.extend((24..30).map(|i| Bar { start: i * H, o: 105.0, h: 106.0, l: 104.0, c: 105.0, v: 1.0, ..Default::default() }));
    assert!(compute(Kind::PrevDay, &[0.0; 4], 1, &b)[20].is_nan(), "no previous day during day 1");
    let ph = last(Kind::PrevDay, [0.0; 4], 1, &b);
    let pl = last(Kind::PrevDay, [0.0; 4], 2, &b);
    let pc = last(Kind::PrevDay, [0.0; 4], 3, &b);
    assert_eq!((ph, pl, pc), (110.0, 90.0, 105.0));
    let pp = (110.0 + 90.0 + 105.0) / 3.0;
    assert!((last(Kind::Pivots, [0.0; 4], 0, &b) - pp).abs() < 1e-9 && (last(Kind::Pivots, [0.0; 4], 1, &b) - (2.0 * pp - 90.0)).abs() < 1e-9);
    // opening range of the first 3 hours of day 2 (00:00 UTC): known only after 03:00
    let or_h = compute(Kind::OpeningRange, &[180.0, 0.0, 0.0, 0.0], 0, &b);
    assert!(or_h[25].is_nan() && or_h[27] == 106.0, "{:?}", &or_h[24..]);
    // volume profile of day 1: the 100-volume bar sits around 99–101
    let poc = last(Kind::VolProfile, p("volume_profile"), 0, &b);
    assert!((99.0..=101.0).contains(&poc), "{poc}");
    // session VWAP resets at 00:00 UTC
    assert!((last(Kind::Vwap, [0.0; 4], 0, &b) - 105.0).abs() < 1e-9);
    // a pivot high is confirmed only `right` bars later
    let ph = compute(Kind::PivotHl, &[3.0, 3.0, 0.0, 0.0], 0, &b);
    assert!(ph[7].is_nan() && ph[8] == 110.0);
}

#[test]
fn bars_from_trades_close_on_time_and_indicators_see_closed_bars_only() {
    let mut t = TfBars::new(60, 100);
    t.trade(1_000, 100.0, 1.0, Some(true));
    t.trade(59_000, 101.0, 2.0, Some(false));
    assert!(t.bars().is_empty(), "the minute is still open");
    t.trade(61_000, 102.0, 1.0, Some(true));
    let b = t.bars();
    assert_eq!(b.len(), 1);
    assert_eq!((b[0].o, b[0].h, b[0].c, b[0].v, b[0].buy, b[0].sell), (100.0, 101.0, 101.0, 3.0, 1.0, 2.0));
    t.advance(125_000);
    assert_eq!(t.bars().len(), 2, "closes without a new trade");
    assert_eq!(compute(Kind::Delta, &[0.0; 4], 1, &t.bars()), vec![-1.0, 0.0]);
    // candles build bigger bars: three 5m candles → one 15m bar
    let mut q = TfBars::new(900, 100);
    for i in 0..3 { q.candle(i * 300_000, 300_000, 10.0 + i as f64, 12.0 + i as f64, 9.0, 11.0 + i as f64, 5.0); }
    assert_eq!(q.bars(), vec![Bar { start: 0, o: 10.0, h: 14.0, l: 9.0, c: 13.0, v: 15.0, ..Default::default() }]);
}

#[test]
fn conditions_with_timeframes_right_side_and_new_operators() {
    let s = Strategy::parse(r#"{"id":"mtf","entry":{"mode":"all","conds":[
        {"f":"ema","tf":900,"n":20,"out":"value","op":">","rhs":{"f":"ema","tf":900,"n":50,"out":"value"}},
        {"f":"price","tf":60,"out":"close","op":"cross_up","rhs":{"f":"vwap","tf":60,"hour":0,"out":"value"}},
        {"f":"rvol","tf":60,"n":20,"op":">","value":1.5},
        {"f":"spread","op":"<=","value":0.05},
        {"f":"ema","tf":14400,"n":50,"op":"rising","bars":3},
        {"f":"price","tf":60,"out":"last","op":"within_pct","value":0.5,"rhs":{"f":"prev_day","tf":3600,"out":"high"},"recent":5}]}}"#).unwrap();
    assert_eq!(s.inds().count(), 8, "ema ×2, price, vwap, rvol, ema 4h, price, prev_day");
    assert!(s.needs_book());
    let c = &s.entry.conds[4];
    assert_eq!((c.op, c.bars), (Op::Rising, 3));
    assert_eq!(s.entry.conds[5].recent, 5);
    assert!(matches!(s.entry.conds[0].rhs, Some(Operand::Ind(_))));
    assert_eq!(Strategy::parse(&s.to_json()).unwrap(), s, "round trip");
    // old saved strategies keep the live RSI measure; with a timeframe it is the bar indicator
    assert!(matches!(Strategy::parse(r#"{"id":"a","entry":{"conds":[{"f":"rsi","n":14,"op":"<","value":30}]}}"#).unwrap().entry.conds[0].lhs, Operand::Market(_)));
    assert!(matches!(Strategy::parse(r#"{"id":"a","entry":{"conds":[{"f":"rsi","tf":300,"op":"<","value":30}]}}"#).unwrap().entry.conds[0].lhs, Operand::Ind(_)));
    for (bad, why) in [
        (r#"{"f":"ema","tf":120,"op":">","value":1}"#, "tf must be"),
        (r#"{"f":"bb","tf":60,"out":"top","op":">","value":1}"#, "unknown output top"),
        (r#"{"f":"spread","op":"rising","bars":3}"#, "rising / falling work on indicators"),
        (r#"{"f":"ema","tf":60,"op":"within_pct","value":1}"#, "needs a right side"),
    ] {
        let e = Strategy::parse(&format!(r#"{{"id":"x","entry":{{"conds":[{bad}]}}}}"#)).unwrap_err();
        assert!(e.contains(why), "{bad} → {e}");
    }
}

#[test]
fn multi_timeframe_candle_backtest_trades_and_reports_unbuildable_timeframes() {
    // 5m candles: a slow fall, then a rise. Entry: 1h close above its EMA(5) AND 15m RSI(14) crosses up 50.
    let s = Strategy::parse(r#"{"id":"mtf","entry":{"mode":"all","conds":[
        {"f":"price","tf":3600,"out":"close","op":">","rhs":{"f":"ema","tf":3600,"n":5}},
        {"f":"rsi","tf":900,"n":14,"op":"cross_up","value":50,"recent":4}]},
        "size_quote":"100","tp_pct":3,"sl_pct":2,"max_positions":1,"cooldown_s":0}"#).unwrap();
    let mut b = Backtest::new(s.clone(), "ETH-USD", d("0.0001"), d("0.01"), 0, false, 300);
    let mut px = 100.0f64;
    for i in 0..600i64 {
        let step = if i < 300 { -0.05 } else { 0.08 };
        let o = px; px += step;
        let (hi, lo) = (o.max(px) + 0.02, o.min(px) - 0.02);
        b.on_candle(&Candle { start_ms: i * 300_000, len_ms: 300_000, open: d(&format!("{o:.4}")), high: d(&format!("{hi:.4}")), low: d(&format!("{lo:.4}")), close: d(&format!("{px:.4}")), volume: d("10") });
    }
    let j = json::parse(&b.finish()).unwrap();
    assert!(j.num("trades").unwrap() >= 1.0, "{:?}", j.num("signals"));
    assert!(j.arr("missing").is_empty());
    // a 1-minute indicator cannot be built from 5-minute candles
    let s1 = Strategy::parse(r#"{"id":"x","entry":{"conds":[{"f":"rsi","tf":60,"op":">","value":50}]}}"#).unwrap();
    assert_eq!(Backtest::new(s1, "ETH-USD", d("0.0001"), d("0.01"), 0, false, 300).missing_data(), ["timeframe"]);
    let s2 = Strategy::parse(r#"{"id":"x","entry":{"conds":[{"f":"funding","tf":3600,"op":">","value":0}]}}"#).unwrap();
    assert_eq!(Backtest::new(s2, "BTC-USD", d("0.0001"), d("0.01"), 0, true, 60).missing_data(), ["futures"]);
}
