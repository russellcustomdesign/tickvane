//! Market analysis math: trend channel angle, aggregation, volumes, largest trades.
use strategy_core::scan::{aggregate, trend, vol_since, MaxTrades, C};

fn bars(f: impl Fn(usize) -> f64) -> Vec<C> {
    (0..30).map(|i| { let c = f(i); C { t: i as i64 * 60_000, o: c, h: c * 1.001, l: c * 0.999, c, v: 2.0 } }).collect()
}

#[test]
fn trend_angle_direction_and_flat() {
    // straight down across the whole range in 20 candles ≈ −45°
    let down = trend(&bars(|i| 200.0 - i as f64 * 2.0)).unwrap();
    assert_eq!(down.dir, -1);
    assert!(down.angle < -40.0 && down.angle > -46.0, "{}", down.angle);
    assert!(down.change_pct < 0.0);
    let up = trend(&bars(|i| 100.0 + i as f64)).unwrap();
    assert_eq!(up.dir, 1);
    assert!(up.angle > 40.0);
    // zig-zag without a direction: flat
    let flat = trend(&bars(|i| if i % 2 == 0 { 100.0 } else { 101.0 })).unwrap();
    assert_eq!(flat.dir, 0);
    assert!(flat.angle.abs() < 10.0);
    assert!(trend(&bars(|_| 1.0)[..10]).is_none(), "fewer than 20 candles");
    assert!(down.width_pct > 0.0);
}

#[test]
fn aggregation_volumes_and_max_trades() {
    let b = bars(|i| 100.0 + i as f64);
    let five = aggregate(&b, 60_000, 5, false);
    assert_eq!(five.len(), 6);
    assert_eq!((five[0].o, five[0].c, five[0].v), (100.0, 104.0, 10.0));
    assert!((five[1].h - 109.0 * 1.001).abs() < 1e-9);
    let part = aggregate(&b[..27], 60_000, 5, true);
    assert_eq!(part.len(), 6, "the newest incomplete group is kept on request");
    assert!((vol_since(&b, 25 * 60_000) - b[25..].iter().map(C::quote_vol).sum::<f64>()).abs() < 1e-9);
    let mut m = MaxTrades::default();
    let t0 = 1_790_000_000_000;
    m.on_trade(t0, 100.0, 1.0);
    m.on_trade(t0 + 1_000, 101.0, 500.0); // buy 50 500
    m.on_trade(t0 + 2_000, 99.0, 1_000.0); // sell 99 000
    m.on_trade(t0 + 3_600_000, 100.0, 10.0); // an hour later: buy 1 000
    let now = t0 + 3_600_000;
    assert_eq!(m.max(now, 1), (1_000.0, 0.0));
    assert_eq!(m.max(now, 240), (50_500.0, 99_000.0));
    assert_eq!(m.max(now, 60), (1_000.0, 0.0));
    assert!(m.span_min(now) >= 60);
}

#[test]
fn live_series_seed_then_trades() {
    use strategy_core::scan::LiveSeries;
    let t0 = 1_790_000_040_000 - 1_790_000_040_000 % 86_400_000; // start of a day
    let mut s = LiveSeries::default();
    // 30 one-minute candles from the venue, falling
    let seed: Vec<C> = (0..30).map(|i| { let c = 200.0 - i as f64 * 2.0; C { t: t0 + i * 60_000, o: c + 1.0, h: c + 1.5, l: c - 0.5, c, v: 1.0 } }).collect();
    s.seed(0, &seed);
    assert_eq!(s.tf[0].len(), 30);
    assert_eq!(s.last_px, 142.0);
    let now = t0 + 30 * 60_000;
    let st = s.stats(now + 10);
    assert_eq!(st.trends[0].unwrap().dir, -1, "falling one-minute candles: short");
    assert!(st.vol1m > 0.0 && st.vol5m > st.vol1m);
    // live trades: a new minute, a gap of 2 minutes filled flat, the open candle not in the trend yet
    s.on_trade(now + 1_000, 150.0, 2.0);
    s.on_trade(now + 2_000, 151.0, 1.0);
    assert_eq!(s.tf[0].back().unwrap().c, 151.0);
    assert_eq!(s.tf[0].back().unwrap().v, 3.0);
    s.on_trade(now + 3 * 60_000 + 5, 152.0, 1.0);
    assert_eq!(s.tf[0].len(), 34, "two empty minutes became flat candles");
    assert_eq!(s.tf[0][31].v, 0.0);
    assert_eq!(s.closed(0, now + 3 * 60_000 + 10).len(), 33);
    // the same trades built the bigger timeframes
    assert_eq!(s.tf[5].len(), 1);
    assert_eq!(s.tf[5][0].c, 152.0);
    // a venue candle for a minute built live replaces it
    s.seed(0, &[C { t: now, o: 149.0, h: 151.0, l: 148.0, c: 150.5, v: 9.0 }]);
    assert_eq!(s.tf[0][30].v, 9.0);
    assert_eq!(s.tf[0].len(), 34);
    let st = s.stats(now + 3 * 60_000 + 10);
    assert_eq!(st.price, 152.0);
}

#[test]
fn filters_parse_and_pass() {
    use strategy_core::scan::{filters_json, parse_filters, passes, Stats, Trend, MaxTrades};
    let txt = r#"[{"id":"f1","name":"Объём + тренд","alerts":true,"conds":[{"f":"vol24","op":">","v":5000000},{"f":"tr1h","op":">","v":30},{"f":"bad","op":">","v":1},{"f":"chg24","op":"=","v":1}]},
                  {"id":"","name":"no id","conds":[]},{"id":"f2","name":"Пусто","conds":[]}]"#;
    let fs = parse_filters(txt).unwrap();
    assert_eq!(fs.len(), 2);
    assert_eq!(fs[0].conds.len(), 2, "unknown fields and operators are dropped");
    assert!(fs[0].alerts);
    assert_eq!(parse_filters(&filters_json(&fs)).unwrap(), fs, "round trip");
    let tr = |a: f64| Some(Trend { angle: a, dir: if a > 10.0 { 1 } else if a < -10.0 { -1 } else { 0 }, change_pct: 0.0, width_pct: 0.0 });
    let mut st = Stats { price: 1.0, chg24: 2.0, vol24: 6e6, vol4h: 0.0, vol5m: 0.0, vol1m: 0.0, trends: [None; 6] };
    assert!(!passes(&fs[0], &st, None, 0), "the 1h trend is not known yet");
    st.trends[3] = tr(45.0);
    assert!(passes(&fs[0], &st, None, 0));
    st.vol24 = 4e6;
    assert!(!passes(&fs[0], &st, None, 0));
    assert!(!passes(&fs[1], &st, None, 0), "no conditions: nothing passes");
    // largest trades
    let mut m = MaxTrades::default();
    m.on_trade(60_000, 10.0, 1.0);
    m.on_trade(60_500, 11.0, 6_000.0);
    let big = parse_filters(r#"[{"id":"b","name":"Крупная покупка","conds":[{"f":"buy1m","op":">","v":50000}]}]"#).unwrap();
    assert!(passes(&big[0], &st, Some(&m), 61_000));
    assert!(!passes(&big[0], &st, None, 61_000));
}

#[test]
fn filter_market_spot_or_futures() {
    use strategy_core::scan::{filters_json, parse_filters};
    let fs = parse_filters(r#"[{"id":"a","name":"A","conds":[]},{"id":"b","name":"B","market":"futures","conds":[{"f":"vol24","op":">","v":1}]}]"#).unwrap();
    assert!(!fs[0].futures && fs[1].futures, "no market = spot");
    let out = filters_json(&fs);
    assert!(out.contains("\"market\":\"spot\"") && out.contains("\"market\":\"futures\""));
    assert_eq!(parse_filters(&out).unwrap(), fs);
}

#[test]
fn order_flow_delta_share_absorption_whales() {
    use strategy_core::scan::{ext, Around, Flow, LiveSeries, C};
    let mut f = Flow::default();
    // 6 minutes: the price stands at 100; each 10 s a buy of 30 000 (up-tick) and a sell of 10 000 (down-tick)
    let t0 = 1_000_000_000_000i64;
    for k in 0..36 {
        let t = t0 + k * 10_000;
        f.on_trade(t, 100.01, 300.0);
        f.on_trade(t + 1, 100.0, 100.0);
    }
    let now = t0 + 360_000;
    let (b, s, n, big) = f.window(now, 300_000).unwrap();
    assert!((b - s - 600_000.0).abs() < 1_000.0, "delta 5m ≈ +600k: {b} {s}");
    assert_eq!(n, 60);
    assert!(big > 0.0 && f.window(now, 3_600_000).is_none(), "1 hour not seen yet");
    let mut ls = LiveSeries::default();
    let one: Vec<C> = (0..10).map(|i| C { t: t0 - 60_000 * 4 + i * 60_000, o: 100.0, h: 100.01, l: 100.0, c: 100.0, v: 400.0 }).collect();
    ls.seed(0, &one);
    ls.last_px = 100.0;
    let e = ext(&ls, Some(&f), &Around { btc: None, breadth: Some(60.0), spread: None, fut: None, spot_px: None, fut_px: None, depth: Some([1000.0, 500.0, 3000.0, 1000.0]), pats: None }, now);
    assert!((e.get("bsh5m").unwrap() - 75.0).abs() < 0.5);
    assert!((e.get("abs5m").unwrap() - 50.0).abs() < 1.0, "price still, 75 % buys → absorption +50");
    assert_eq!(e.get("whl5m").map(|x| x.round()), Some(100.0), "every trade here is 10 000 or more");
    assert_eq!(e.get("brd1h"), Some(60.0));
    assert_eq!(e.get("bimb1"), Some(50.0), "(3000 − 1000) ÷ 4000");
    assert_eq!(e.get("dep05a"), Some(500.0));
}

#[test]
fn volatility_levels_and_market_link() {
    use strategy_core::scan::{atr_pct, corr_beta, poc, realized_vol, vwap, C};
    let bars: Vec<C> = (0..300).map(|i| { let c = 100.0 + (i as f64 * 0.3).sin(); C { t: i * 60_000, o: c, h: c + 0.2, l: c - 0.2, c, v: 10.0 } }).collect();
    assert!(realized_vol(&bars, 60).unwrap() > 0.1);
    assert!(atr_pct(&bars, 14).unwrap() > 0.3);
    assert!((vwap(&bars, 0).unwrap() - 100.0).abs() < 0.2);
    assert!((poc(&bars, 0, 100.0).unwrap() - 100.0).abs() < 1.2);
    let twice: Vec<C> = bars.iter().map(|b| C { c: 100.0 + (b.c - 100.0) * 2.0, ..*b }).collect();
    let (c, beta) = corr_beta(&twice, &bars, 300 * 60_000, 60).unwrap();
    assert!(c > 0.99 && (beta - 2.0).abs() < 0.1, "{c} {beta}");
}

#[test]
fn extra_fields_in_filters_and_futures_oi() {
    use strategy_core::scan::{parse_filters, passes_x, Ext, FutInfo, Stats};
    let fs = parse_filters(r#"[{"id":"a","name":"A","conds":[{"f":"abs5m","op":">","v":30},{"f":"oi1h","op":">","v":5}]}]"#).unwrap();
    assert_eq!(fs[0].conds.len(), 2, "extra fields are filter fields");
    let mut e = Ext::default();
    e.set("abs5m", Some(40.0));
    assert!(!passes_x(&fs[0], &Stats::default(), None, &e, 0), "oi1h unknown");
    let mut fi = FutInfo::default();
    fi.on_list(0, Some(0.0001), Some(1000.0), 0.01, 60_000.0);
    fi.on_list(3_600_000, Some(0.0001), Some(1100.0), 0.01, 60_000.0);
    assert!((fi.oi_1h(3_600_000).unwrap() - 10.0).abs() < 1e-9);
    e.set("oi1h", fi.oi_1h(3_600_000));
    assert!(passes_x(&fs[0], &Stats::default(), None, &e, 0));
}

#[test]
fn flow_side_from_the_book_wins_over_the_tick_rule() {
    use strategy_core::scan::Flow;
    let mut f = Flow::default();
    f.on_trade_side(1_000, 100.0, 1.0, Some(true));
    f.on_trade_side(1_001, 99.0, 1.0, Some(true)); // a lower price but at the ask: still a buy
    let (b, s, _, _) = f.window(61_000, 60_000).unwrap();
    assert!(b > 190.0 && s == 0.0);
}

#[test]
fn stablecoins_are_known() {
    use strategy_core::scan::is_stable;
    assert!(is_stable("USDT-USD") && is_stable("usdc-eur") && is_stable("PYUSD-USD") && is_stable("EURC-USDC"));
    assert!(!is_stable("BTC-USD") && !is_stable("USUAL-USD") && !is_stable("ETH-USDC"));
}

#[test]
fn market_regime_and_futures_of_a_spot_coin() {
    use strategy_core::scan::{ext, Around, FutInfo, LiveSeries, C};
    let t0 = 1_000_000_000_000i64;
    // BTC: 100 → 104 over 5 hours of 1-minute candles (+0.8 % an hour)
    let bars: Vec<C> = (0..300).map(|i| { let c = 100.0 * (1.0 + 0.04 * i as f64 / 300.0); C { t: t0 + i * 60_000, o: c, h: c, l: c, c, v: 1.0 } }).collect();
    let mut btc = LiveSeries::default();
    btc.seed(0, &bars);
    btc.last_px = 104.0;
    let now = t0 + 300 * 60_000;
    let mut fut = FutInfo::default();
    fut.on_list(now, Some(0.0001), Some(10.0), 1.0, 105.0);
    let e = ext(&btc, None, &Around { btc: Some(&btc), breadth: None, spread: None, fut: Some(&fut), spot_px: None, fut_px: Some(105.04), depth: None, pats: None }, now);
    let (h1, h4) = (e.get("btc1h").unwrap(), e.get("btc4h").unwrap());
    assert!((h1 - 0.8).abs() < 0.1 && (h4 - 3.2).abs() < 0.2, "btc1h {h1} btc4h {h4}");
    assert!((e.get("basis").unwrap() - 1.0).abs() < 0.05, "futures 105.04 over spot 104 = +1 %");
    assert!((e.get("fund").unwrap() - 0.01).abs() < 1e-9);
}
