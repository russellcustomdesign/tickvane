//! Tick strategies: market data, every detector on made-up trade streams, EMA formulas, session, the bot.
use strategy_core::tick::bot::{Bot, Cmd, Env, OrderView, PosView};
use strategy_core::tick::detect::{self, Ctx, DetState};
use strategy_core::tick::market::{Book, TickMarket};
use strategy_core::tick::{schema_json, TickStrategy, PARAMS, TYPES};

const T0: i64 = 1_790_000_000_000;

fn strat(ty: &str, p: &str) -> TickStrategy {
    TickStrategy::parse(&format!(r#"{{"kind":"tick","type":"{ty}","id":"t_{ty}","name":"{ty}","p":{{{p}}}}}"#)).unwrap()
}
/// `secs` seconds of trades every 250 ms at a price given by `f(ms since start)`, `qty` each.
fn feed(m: &mut TickMarket, from: i64, secs: i64, qty: f64, f: impl Fn(i64) -> f64) {
    let mut t = 0;
    while t < secs * 1000 { m.on_trade(from + t, f(t), qty); t += 250; }
}
fn ctx(m: &TickMarket) -> Ctx<'static> { Ctx { btc: None, now: m.now, zones: None } }

#[test]
fn format_defaults_limits_and_schema() {
    let s = strat("drop", r#""drop_pct": 500, "order_size": 25, "role": "nonsense", "whitelist": "btc-usd, eth-usd""#);
    assert_eq!(s.num("drop_pct"), 90.0, "clamped to the limit");
    assert_eq!(s.num("order_size"), 25.0);
    assert_eq!(s.text("role"), "trade", "unknown choice falls back to the default");
    assert_eq!(s.list("whitelist"), vec!["BTC-USD", "ETH-USD"]);
    assert_eq!(strat("drop", r#""pairs": "all""#).text("pairs"), "usd", "old «all» = every USD pair");
    assert_eq!(strat("drop", r#""pairs": "usdc""#).text("pairs"), "usdc");
    assert!(!s.p.contains_key("wall_time_s"), "only its own type's parameters");
    let back = TickStrategy::parse(&s.to_json()).unwrap();
    assert_eq!(back, s);
    assert!(TickStrategy::parse(r#"{"kind":"tick","type":"liquidations","id":"x"}"#).is_err());
    assert!(TickStrategy::parse(r#"{"kind":"tick","type":"corridor","id":"x","p":{"cor_price":2,"cor_price_min":3}}"#).is_err());
    assert!(TickStrategy::parse(r#"{"kind":"tick","type":"ema","id":"x"}"#).is_err(), "old EMA strategy files no longer load");
    // «sell by formula» was removed (owner 2026-11-24): an old file with it still loads, the key is dropped
    assert!(!TickStrategy::parse(r#"{"kind":"tick","type":"drop","id":"x","p":{"sell_ema":"EMA(5s,1s) > 1"}}"#).unwrap().to_json().contains("sell_ema"));
    assert!(TickStrategy::parse(r#"{"kind":"tick","type":"combo","id":"x"}"#).is_err());
    let sch = schema_json();
    assert!(sch.contains("\"drop_pct\"") && sch.contains("\"tabs\":[\"main\""));
    assert_eq!(TYPES.len(), 17);
    assert!(!TYPES.contains(&"ema"), "the EMA strategy was removed (owner)");
    // every parameter key is unique
    let mut keys: Vec<&str> = PARAMS.iter().map(|p| p.key).collect();
    keys.sort();
    let n = keys.len(); keys.dedup();
    assert_eq!(keys.len(), n);
}

#[test]
fn market_spans_deltas_and_tick_rule() {
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 60, 1.0, |t| 100.0 + t as f64 / 1000.0);
    assert!((m.last().unwrap() - 159.75).abs() < 1e-9);
    let d = m.delta(30.0).unwrap();
    assert!((d - (159.75 / 129.75 - 1.0) * 100.0).abs() < 0.01, "{d}");
    let sp = m.recent(10.0);
    assert_eq!(sp.n, 41, "both ends: the newest trade counts");
    assert!(sp.bv > 0.0 && sp.sv == 0.0, "rising prices = buys");
    m.on_trade(T0 + 60_000, 150.0, 2.0);
    assert!(m.recent(0.5).sv > 0.0, "a lower trade is a sell");
    assert_eq!(m.sec_closes(5).len(), 5);
    assert!(m.live_for(60_000) && !m.live_for(62_000));
    // warm-up candles fill the minutes, not the live time
    let mut w = TickMarket::new("Y-USD");
    w.warm(&[(T0, 10.0, 11.0, 9.0, 10.5, 100.0), (T0 + 60_000, 10.5, 12.0, 10.0, 11.0, 50.0)], 1);
    assert_eq!(w.mins.len(), 2);
    assert!(!w.live_for(1));
    assert!((w.vol_24h() - (100.0 * 10.5 + 50.0 * 11.0)).abs() < 1.0);
}

#[test]
fn drop_detects_a_fall_from_the_zone_peak() {
    let s = strat("drop", r#""drop_time_s": 60, "drop_ma_s": 10, "drop_last_ma": 0, "drop_pct": 2"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 50, 1.0, |_| 100.0);
    feed(&mut m, T0 + 50_000, 12, 1.0, |t| 100.0 - t as f64 / 1000.0 * 0.15);
    let mut st = DetState::default();
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none(), "−1.6 % is not enough");
    m.on_trade(T0 + 62_100, 97.5, 1.0);
    let d = detect::detect(&s, &m, &mut st, &ctx(&m)).expect("−2.5 % from the 100 zone");
    assert!(!d.short && (d.px - 97.5).abs() < 1e-9);
}

#[test]
fn walls_need_the_wall_to_stand() {
    let s = strat("walls", r#""wall_time_s": 10, "wall_price_delta": 1, "wall_buy_deep": 3, "wall_buy_volume": 50000, "wall_buy_to_daily": 0, "wall_sell_deep": 5, "wall_sell_to_buy": 30"#);
    let mut m = TickMarket::new("X-USD");
    let mut st = DetState::default();
    let book = |ts| Book { ts, bids: vec![(99.0, 600.0), (98.0, 10.0)], asks: vec![(101.0, 50.0)] };
    let mut fired = 0;
    for k in 0..15 {
        let ts = T0 + k * 1000;
        m.on_trade(ts, 100.0, 1.0);
        m.set_book(book(ts));
        if detect::detect(&s, &m, &mut st, &Ctx { btc: None, now: ts, zones: None }).is_some() { fired += 1; assert!(k >= 10); }
    }
    assert_eq!(fired, 1);
    // a sell wall too big: nothing
    let mut st = DetState::default();
    let mut m2 = TickMarket::new("X-USD");
    for k in 0..15 {
        let ts = T0 + k * 1000;
        m2.on_trade(ts, 100.0, 1.0);
        m2.set_book(Book { ts, bids: vec![(99.0, 600.0)], asks: vec![(101.0, 400.0)] });
        assert!(detect::detect(&s, &m2, &mut st, &Ctx { btc: None, now: ts, zones: None }).is_none());
    }
}

#[test]
fn pump_needs_rise_buys_and_volume() {
    let s = strat("pump", r#""pump_interval": "4", "pump_raise": 2, "pump_buys_per_s": 3, "pump_vol_per_s": 500, "pump_prev_price": true"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 100.0);
    let mut st = DetState::default();
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none());
    feed(&mut m, T0 + 20_000, 4, 10.0, |t| 100.0 + t as f64 / 1000.0 * 0.8);
    let d = detect::detect(&s, &m, &mut st, &ctx(&m)).expect("+3 % in 4 s with heavy buying");
    assert!(d.buy < d.px, "entry from 2 s before the spike top");
}

#[test]
fn strike_catches_a_spike_down_and_sets_buy_and_sell_inside_it() {
    let s = strat("strike", r#""strike_depth": 3, "strike_volume": 100, "strike_buy_level": 0, "strike_sell_level": 80"#);
    let mut m = TickMarket::new("X-USD");
    let mut st = DetState::default();
    feed(&mut m, T0, 10, 1.0, |_| 100.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none());
    for (i, px) in [99.0, 97.0, 95.0, 94.0].iter().enumerate() { m.on_trade(T0 + 10_000 + i as i64 * 50, *px, 2.0); }
    let d = detect::detect(&s, &m, &mut st, &ctx(&m)).expect("6 % spike");
    assert!((d.buy - 94.0).abs() < 1e-6, "buy at the spike low: {}", d.buy);
    let sell = d.sell.unwrap();
    assert!(sell > 98.0 && sell < 100.0, "80 % of the depth back up: {sell}");
}

#[test]
fn strike_waits_for_the_dip_to_turn() {
    let s = strat("strike", r#""strike_depth": 3, "strike_wait_dip": true"#);
    let mut m = TickMarket::new("X-USD");
    let mut st = DetState::default();
    feed(&mut m, T0, 10, 1.0, |_| 100.0);
    detect::detect(&s, &m, &mut st, &ctx(&m));
    m.on_trade(T0 + 10_000, 96.0, 1.0); m.on_trade(T0 + 10_050, 95.0, 1.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none(), "still falling");
    m.on_trade(T0 + 10_100, 94.5, 1.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none());
    m.on_trade(T0 + 10_200, 95.2, 1.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_some(), "a higher trade after the low");
}

#[test]
fn volumes_compare_short_buying_with_the_usual_flow() {
    let s = strat("volumes", r#""vol_short_s": 10, "vol_long_s": 120, "vol_bv_short": 1000, "vol_bv_short_to_long": 3, "vol_bv_to_sv_short": 2"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 130, 0.2, |t| 100.0 + ((t / 250) % 2) as f64 * 0.01);
    let mut st = DetState::default();
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none());
    feed(&mut m, T0 + 130_000, 10, 5.0, |t| 100.0 + t as f64 / 10_000.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_some());
}

#[test]
fn waves_signed_price_and_volume_steps() {
    let s = strat("waves", r#""wave_t0": 20, "wave_t1": 10, "wave_t2": 10, "wave_t3": 5, "wave_p1": -0.5, "wave_p2": 0, "wave_p3": 0.3, "wave_v3": 50"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 100.0);
    feed(&mut m, T0 + 20_000, 10, 1.0, |_| 99.0);
    feed(&mut m, T0 + 30_000, 10, 1.0, |_| 99.0);
    let mut st = DetState::default();
    feed(&mut m, T0 + 40_000, 5, 1.0, |_| 99.1);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none(), "+0.1 % and same volume");
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 100.0);
    feed(&mut m, T0 + 20_000, 20, 1.0, |_| 99.0);
    feed(&mut m, T0 + 40_000, 5, 3.0, |_| 99.5);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_some());
}

#[test]
fn delta_activity_and_volume_growth() {
    let s = strat("delta", r#""delta_interval_s": 30, "delta_short_s": 5, "delta_price": 1, "delta_vol_raise": 100"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 30, 0.5, |_| 100.0);
    feed(&mut m, T0 + 30_000, 30, 2.0, |t| 100.0 + (t as f64 / 3000.0).sin() * 2.0);
    let mut st = DetState::default();
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_some());
    let mut quiet = TickMarket::new("X-USD");
    feed(&mut quiet, T0, 60, 1.0, |_| 100.0);
    assert!(detect::detect(&s, &quiet, &mut st, &ctx(&quiet)).is_none());
}

#[test]
fn spread_finds_a_flat_dense_range_and_prices_inside_it() {
    let s = strat("spread", r#""sp_time_s": 2, "sp_density": 50, "sp_density_prev": 0, "sp_parts": 4, "sp_spread": 0.3, "sp_buy_in": 20, "sp_sell_in": 80, "sp_reduce_ms": 0"#);
    let mut m = TickMarket::new("X-USD");
    m.tick = 0.01;
    // every 50 ms alternate 100.0 / 100.5 → each 100 ms bucket has two prices
    let mut t = 0;
    while t < 5_000 { m.on_trade(T0 + t, if (t / 50) % 2 == 0 { 100.0 } else { 100.5 }, 1.0); t += 50; }
    let mut st = DetState::default();
    let d = detect::detect(&s, &m, &mut st, &ctx(&m)).expect("flat 0.5 % range");
    assert!((d.buy - 100.1).abs() < 1e-6 && (d.sell.unwrap() - 100.4).abs() < 1e-6, "{} {:?}", d.buy, d.sell);
    // a one-sided run is not flat
    let mut r = TickMarket::new("X-USD");
    let mut t = 0;
    while t < 5_000 { r.on_trade(T0 + t, 100.0 + t as f64 / 1000.0 + if (t / 50) % 2 == 0 { 0.0 } else { 0.5 }, 1.0); t += 50; }
    assert!(detect::detect(&s, &r, &mut DetState::default(), &ctx(&r)).is_none());
}

#[test]
fn hook_spike_rollback_hold_then_order_inside() {
    let s = strat("hook", r#""hook_time_s": 3, "hook_depth": 2, "hook_rollback": 30, "hook_rollback_wait_ms": 200, "hook_interpolate": "2", "hook_initial_price": 25, "hook_sell_level": 75, "hook_sell_fixed": true, "hook_distance": 10"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 5, 1.0, |_| 100.0);
    let mut st = DetState::default();
    let at = T0 + 5_000;
    for (i, px) in [98.0, 96.0, 97.0, 97.5].iter().enumerate() { m.on_trade(at + i as i64 * 100, *px, 1.0); }
    assert!(detect::detect(&s, &m, &mut st, &Ctx { btc: None, now: at + 300, zones: None }).is_none(), "rollback must hold 200 ms");
    m.on_trade(at + 600, 97.4, 1.0);
    let d = detect::detect(&s, &m, &mut st, &Ctx { btc: None, now: at + 600, zones: None }).expect("hook");
    assert!((d.buy - 97.0).abs() < 1e-6, "25 % up from the 96 low of a 4-point spike: {}", d.buy);
    assert!((d.sell.unwrap() - 99.0).abs() < 1e-6);
    assert!(d.track.is_some());
}

#[test]
fn activity_finds_a_series_of_equal_orders() {
    let s = strat("activity", r#""act_time_s": 15, "act_order_min": 100, "act_order_max": 1000, "act_order_step": 1, "act_e_min": 25, "act_count_min": 10"#);
    let mut m = TickMarket::new("X-USD");
    let mut t = 0;
    let mut k = 0;
    while t < 20_000 {
        // every third trade is the robot's 179 USD; the others vary
        let usd = if k % 3 == 0 { 179.0 } else { 150.0 + (k * 37 % 500) as f64 };
        m.on_trade(T0 + t, 1.0, usd);
        t += 200; k += 1;
    }
    let d = detect::detect(&s, &m, &mut DetState::default(), &ctx(&m)).expect("series");
    assert!(d.note.contains("179"), "{}", d.note);
}

#[test]
fn alerts_cross_the_level_once_per_crossing() {
    let s = strat("alerts", r#""alert_price": 100, "alert_dir": "up""#);
    let mut m = TickMarket::new("X-USD");
    let mut st = DetState::default();
    m.on_trade(T0, 99.0, 1.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none());
    m.on_trade(T0 + 100, 100.5, 1.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_some());
    m.on_trade(T0 + 200, 100.7, 1.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none());
    m.on_trade(T0 + 300, 99.5, 1.0);
    assert!(detect::detect(&s, &m, &mut st, &ctx(&m)).is_none(), "down crossing ignored");
}

#[test]
fn bot_places_a_grid_with_targets_and_respects_limits() {
    let s = strat("top", r#""orders_count": 3, "orders_step": 1, "orders_grow": 100, "order_size": 10, "sell_pct": 2, "stop_pct": 1, "one_per_pair": false, "max_active": 5, "next_detect_s": 60"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 100.0);
    let mut b = Bot::new();
    let det = detect::Detect::at(false, 100.0, "top|pair=X-USD".into());
    let env = Env { ctx: Ctx { btc: None, now: m.now, zones: None }, external: Some(&det), ..Default::default() };
    let cmds = b.step(&s, &m, &env, &[], &[]);
    let buys: Vec<_> = cmds.iter().filter_map(|c| if let Cmd::Buy { price, usd, tp, sl, .. } = c { Some((*price, *usd, *tp, *sl)) } else { None }).collect();
    assert_eq!(buys.len(), 3);
    assert!((buys[1].0 - 99.0).abs() < 1e-9 && (buys[2].1 - 40.0).abs() < 1e-9);
    assert!((buys[0].2.unwrap() - 102.0).abs() < 1e-9 && (buys[0].3.unwrap() - 99.0).abs() < 1e-9);
    assert!(cmds.iter().any(|c| matches!(c, Cmd::Detected { .. })));
    // the next detection waits `next_detect_s`
    assert!(!b.step(&s, &m, &env, &[], &[]).iter().any(|c| matches!(c, Cmd::Buy { .. })));
    assert_eq!(b.waiting_for, "next_detect");
    // signal role never buys; shorts on spot become signals
    let sig = strat("top", r#""role": "signal""#);
    assert!(Bot::new().step(&sig, &m, &env, &[], &[]).iter().any(|c| matches!(c, Cmd::Signal { .. })));
    let sh = strat("top", r#""side": "short""#);
    let dshort = detect::Detect::at(true, 100.0, "top|pair=X-USD".into());
    let c = Bot::new().step(&sh, &m, &Env { external: Some(&dshort), ..env }, &[], &[]);
    assert!(c.iter().any(|c| matches!(c, Cmd::Signal { short: true, .. })) && !c.iter().any(|c| matches!(c, Cmd::Buy { .. })));
}

#[test]
fn bot_manages_positions_and_cancels_old_orders() {
    let s = strat("top", r#""trailing_pct": 1, "trailing_from": 0.5, "auto_cancel_s": 30, "time_stop_s": 600, "price_down_s": 60, "price_down_pct": 0.5, "price_down_min": 0"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 102.0);
    let mut b = Bot::new();
    let env = Env { ctx: Ctx { btc: None, now: m.now, zones: None }, ..Default::default() };
    let pos = PosView { id: 7, entry: 100.0, opened: m.now - 125_000, tp: Some(103.0), sl: Some(98.0), short: false };
    let old = OrderView { id: 9, price: 99.0, placed: m.now - 31_000 };
    let cmds = b.step(&s, &m, &env, &[old], &[pos]);
    assert!(cmds.contains(&Cmd::Cancel { order: 9, why: "auto_cancel" }));
    let exit = cmds.iter().find_map(|c| if let Cmd::SetExit { tp, sl, .. } = c { Some((*tp, *sl)) } else { None }).unwrap();
    assert!((exit.1.unwrap() - 102.0 * 0.99).abs() < 1e-9, "trailing 1 % under the 102 peak");
    assert!((exit.0.unwrap() - 102.0).abs() < 1e-9, "two 60 s steps lower the target by 2 × 0.5 %");
    let late = PosView { opened: m.now - 601_000, ..pos };
    assert!(Bot::new().step(&s, &m, &env, &[], &[late]).contains(&Cmd::Close { pos: 7, why: "time_stop" }));
}

#[test]
fn corridor_keeps_its_order_inside_the_band() {
    let s = strat("corridor", r#""cor_price": 3, "cor_price_min": 2, "cor_follow": false, "cor_replace_delay_s": 1, "cor_raise_wait_s": 0, "auto_cancel_s": 3600"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 10, 1.0, |_| 100.0);
    let mut b = Bot::new();
    let env = |m: &TickMarket| Env { ctx: Ctx { btc: None, now: m.now, zones: None }, ..Default::default() };
    let c = b.step(&s, &m, &env(&m), &[], &[]);
    let p = c.iter().find_map(|c| if let Cmd::Buy { price, .. } = c { Some(*price) } else { None }).unwrap();
    assert!((p - 97.0).abs() < 1e-9);
    let o = OrderView { id: 1, price: 97.0, placed: m.now };
    // price falls to 98.5: the order is 1.5 % away (< 2 %) → moved after 1 s
    m.on_trade(m.now + 100, 98.5, 1.0);
    assert!(!b.step(&s, &m, &env(&m), &[o], &[]).iter().any(|c| matches!(c, Cmd::Move { .. })));
    m.on_trade(m.now + 1_100, 98.5, 1.0);
    let mv = b.step(&s, &m, &env(&m), &[o], &[]).into_iter().find_map(|c| if let Cmd::Move { price, .. } = c { Some(price) } else { None }).unwrap();
    assert!((mv - 98.5 * 0.97).abs() < 1e-9);
    // price runs up: the order is too far (> 4 %) → moved up at once (raise wait 0)
    let o2 = OrderView { id: 1, price: mv, placed: m.now };
    m.on_trade(m.now + 100, 103.0, 1.0);
    m.on_trade(m.now + 100, 103.0, 1.0);
    assert!(b.step(&s, &m, &env(&m), &[o2], &[]).iter().any(|c| matches!(c, Cmd::Move { .. })));
}

#[test]
fn top_pick_follows_or_fades_the_trend() {
    let s = strat("top", r#""top_delta_min": 3, "top_same_direction": true"#);
    let c = vec![("A-USD".to_string(), 2.0, 1.0), ("B-USD".into(), -6.0, -2.0), ("C-USD".into(), 4.0, 1.0)];
    assert_eq!(detect::top_pick(&s, &c), Some(("B-USD".into(), true)));
    let f = strat("top", r#""top_delta_min": 3, "top_same_direction": false"#);
    assert_eq!(detect::top_pick(&f, &c), Some(("B-USD".into(), false)));
    assert_eq!(detect::top_pick(&s, &c[..1]), None);
}

/// The UI reads the parameter table from src/app/tick-schema.json; it must match the Rust table.
/// Regenerate with: UPDATE_TICK_SCHEMA=1 cargo test --test tick schema_file
#[test]
fn schema_file_matches_the_ui_copy() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/app/tick-schema.json");
    let now = schema_json();
    if std::env::var("UPDATE_TICK_SCHEMA").is_ok() { std::fs::write(&path, &now).unwrap(); }
    let file = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(file.trim(), now.trim(), "src/app/tick-schema.json is out of date: UPDATE_TICK_SCHEMA=1 cargo test --test tick");
}

#[test]
fn grid_modes_and_busy_pair() {
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 100.0);
    let det = detect::Detect::at(false, 100.0, "top|pair=X-USD".into());
    let env = Env { ctx: Ctx { btc: None, now: m.now, zones: None }, external: Some(&det), ..Default::default() };
    let o1 = OrderView { id: 1, price: 99.0, placed: m.now }; let o2 = OrderView { id: 2, price: 98.0, placed: m.now };
    let p0 = PosView { id: 10, entry: 100.0, opened: m.now, tp: Some(101.0), sl: None, short: false };
    // cancel the rest: one order filled → the other entries go
    let s = strat("top", r#""grid_mode": "cancel_rest", "one_per_pair": false, "max_active": 10"#);
    let c = Bot::new().step(&s, &m, &env, &[o1, o2], &[p0]);
    assert!(c.contains(&Cmd::Cancel { order: 1, why: "grid_filled" }) && c.contains(&Cmd::Cancel { order: 2, why: "grid_filled" }));
    // keep until a target: one position closed at its TP → the others close, the orders go
    let s = strat("top", r#""grid_mode": "keep_until_tp", "one_per_pair": false, "max_active": 10"#);
    let mut b = Bot::new();
    let p1 = PosView { id: 11, entry: 99.0, opened: m.now, tp: Some(100.98), sl: None, short: false };
    let p2 = PosView { id: 12, entry: 98.0, opened: m.now, tp: Some(99.96), sl: None, short: false };
    assert!(!b.step(&s, &m, &env, &[o2], &[p1, p2]).iter().any(|c| matches!(c, Cmd::Close { .. })));
    m.on_trade(m.now + 100, 101.0, 1.0);
    let env2 = Env { ctx: Ctx { btc: None, now: m.now, zones: None }, ..env };
    let c = b.step(&s, &m, &env2, &[o2], &[p2]);
    assert!(c.contains(&Cmd::Close { pos: 12, why: "grid_tp" }) && c.contains(&Cmd::Cancel { order: 2, why: "grid_tp" }));
    // independent: nothing happens to the others
    let s = strat("top", r#""one_per_pair": false, "max_active": 10"#);
    let mut b = Bot::new();
    b.step(&s, &m, &env2, &[o2], &[p1, p2]);
    m.on_trade(m.now + 100, 101.5, 1.0);
    assert!(!b.step(&s, &m, &Env { ctx: Ctx { btc: None, now: m.now, zones: None }, ..env }, &[o2], &[p2]).iter().any(|c| matches!(c, Cmd::Close { .. } | Cmd::Cancel { .. })));
    // busy pair: an open position blocks new entries on this pair
    let s = strat("top", r#""pair_busy": true, "one_per_pair": false, "max_active": 10"#);
    let mut b = Bot::new();
    assert!(!b.step(&s, &m, &env, &[], &[p0]).iter().any(|c| matches!(c, Cmd::Buy { .. })));
    assert_eq!(b.waiting_for, "pair_busy");
    assert!(Bot::new().step(&s, &m, &env, &[], &[]).iter().any(|c| matches!(c, Cmd::Buy { .. })));
}

#[test]
fn the_terminal_loss_limits_stop_new_entries_for_the_day() {
    use strategy_core::tick::bot::AlgoLimits;
    // the strategy's own old limits are ignored: the terminal's limits decide
    let s = strat("top", r#""order_size": 10, "loss_limit_usd": 5, "loss_streak": 3"#);
    assert!(!s.p.contains_key("loss_limit_usd"));
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 100.0);
    let det = detect::Detect::at(false, 100.0, "top|pair=X-USD".into());
    let lim = AlgoLimits { strat_day_loss: 5.0, strat_streak: 3, ..Default::default() };
    let env = Env { ctx: Ctx { btc: None, now: m.now, zones: None }, external: Some(&det), limits: lim, ..Default::default() };
    let buys = |e: &Env| Bot::new().step(&s, &m, e, &[], &[]).iter().any(|c| matches!(c, Cmd::Buy { .. }));
    assert!(buys(&env));
    assert!(buys(&Env { loss_today: 4.9, loss_streak: 2, ..env }));
    // 5 USD lost today, or three losing trades in a row: no new entries
    let mut b = Bot::new();
    assert!(!b.step(&s, &m, &Env { loss_today: 5.0, ..env }, &[], &[]).iter().any(|c| matches!(c, Cmd::Buy { .. })));
    assert_eq!(b.waiting_for, "loss_limit");
    assert!(!buys(&Env { loss_streak: 3, ..env }));
    // 0 = off
    assert!(buys(&Env { loss_today: 1e6, loss_streak: 99, limits: AlgoLimits::default(), ..env }));
    // all strategies together
    let all = AlgoLimits { all_day_loss: 20.0, all_streak: 6, max_positions: 10, per_strategy: 7, ..Default::default() };
    assert_eq!(all.all_stopped(19.9, 5, 9), None);
    assert_eq!(all.all_stopped(20.0, 0, 0), Some("all_day_loss"));
    assert_eq!(all.all_stopped(0.0, 6, 0), Some("all_streak"));
    assert_eq!(all.all_stopped(0.0, 0, 10), Some("max_positions"));
    assert_eq!(AlgoLimits::default().all_stopped(1e9, 999, 9999), None);
    let back = AlgoLimits::parse(&all.to_json()).unwrap();
    assert_eq!(back, all);
    // positions + orders of one strategy over all its pairs (owner 2026-11-29): the terminal's number over the strategy's own
    let one = |n: u32, total: usize| buys(&Env { active_total: total, limits: AlgoLimits { per_strategy: n, ..Default::default() }, ..env });
    assert!(!one(0, 1), "0 = the strategy's own «Макс. активных» (1)");
    assert!(one(10, 9) && !one(10, 10));
    // a coin: a pause after a loss, all strategies in one coin, trades of one strategy in one coin a day
    // the spread limit: 0.5 % when the file has none, the owner's value (0 = off) otherwise
    assert_eq!(AlgoLimits::parse("{}").unwrap().max_spread, 0.5);
    assert_eq!(AlgoLimits::parse(r#"{"max_spread":0}"#).unwrap().max_spread, 0.0);
    assert_eq!(AlgoLimits::parse(&AlgoLimits { max_spread: 0.8, ..Default::default() }.to_json()).unwrap().max_spread, 0.8);
    let l = AlgoLimits { loss_pause_min: 30, per_coin: 3, coin_day: 5, ..Default::default() };
    let now = 10_000_000;
    assert_eq!(l.coin_block(now, Some(now - 29 * 60_000), 0, 0), Some("loss_pause"));
    assert_eq!(l.coin_block(now, Some(now - 31 * 60_000), 0, 0), None);
    assert_eq!(l.coin_block(now, None, 3, 0), Some("coin_full"));
    assert_eq!(l.coin_block(now, None, 2, 5), Some("coin_day"));
    assert_eq!(l.coin_block(now, None, 2, 4), None);
    assert_eq!(AlgoLimits::default().coin_block(now, Some(now), 99, 99), None, "0 = off");
    assert_eq!(AlgoLimits::parse(&l.to_json()).unwrap(), l);
}

#[test]
fn filters_tab_gate() {
    let s = TickStrategy::parse(r#"{"kind":"tick","type":"drop","id":"x","p":{"flt_conds":"[{\"f\":\"abs5m\",\"op\":\">\",\"v\":30},{\"f\":\"vol24\",\"op\":\">\",\"v\":5000000}]","flt_saved":"f1, f2"}}"#).unwrap();
    let (c, saved) = s.gate().unwrap();
    assert!(c.contains("abs5m"));
    assert_eq!(saved, vec!["f1".to_string(), "f2".to_string()]);
    assert!(TickStrategy::parse(r#"{"kind":"tick","type":"drop","id":"x","p":{}}"#).unwrap().gate().is_none(), "no gate by default");
    assert!(TickStrategy::parse(r#"{"kind":"tick","type":"drop","id":"x","p":{"flt_conds":"[{\"f\":\"nope\",\"op\":\">\",\"v\":1}]"}}"#).unwrap_err().contains("flt_conds"));
}

#[test]
fn leaving_the_gate_cancels_the_entry_and_blocks_new_ones() {
    let s = strat("top", r#""order_size": 10, "flt_saved": "f1""#);
    assert!(s.flag("flt_cancel"), "on by default");
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 100.0);
    let det = detect::Detect::at(false, 100.0, "top|pair=X-USD".into());
    let order = OrderView { id: 7, price: 99.0, placed: m.now };
    let env = Env { ctx: Ctx { btc: None, now: m.now, zones: None }, external: Some(&det), ..Default::default() };
    // inside the gate: the fresh order stays
    assert!(!Bot::new().step(&s, &m, &env, &[order], &[]).iter().any(|c| matches!(c, Cmd::Cancel { .. })));
    // outside: the order is cancelled, nothing new is bought
    let mut b = Bot::new();
    let out = b.step(&s, &m, &Env { gate_out: true, ..env }, &[order], &[]);
    assert!(out.iter().any(|c| matches!(c, Cmd::Cancel { order: 7, why: "gate_out" })));
    assert!(!out.iter().any(|c| matches!(c, Cmd::Buy { .. })));
    // switched off: the order stays, but still no new entries off the gate
    let keep = strat("top", r#""order_size": 10, "flt_saved": "f1", "flt_cancel": false"#);
    let out = Bot::new().step(&keep, &m, &Env { gate_out: true, ..env }, &[order], &[]);
    assert!(!out.iter().any(|c| matches!(c, Cmd::Cancel { .. }) || matches!(c, Cmd::Buy { .. })));
}

#[test]
fn corridor_chases_every_price_move_beyond_the_step() {
    let s = strat("corridor", r#""cor_price": 3, "cor_price_min": 2, "cor_step": 0.05, "cor_replace_delay_s": 0, "cor_raise_wait_s": 0, "auto_cancel_s": 3600"#);
    assert!(s.flag("cor_follow"), "on by default");
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 10, 1.0, |_| 100.0);
    let mut b = Bot::new();
    let env = |m: &TickMarket| Env { ctx: Ctx { btc: None, now: m.now, zones: None }, ..Default::default() };
    b.step(&s, &m, &env(&m), &[], &[]);
    let o = OrderView { id: 1, price: 97.0, placed: m.now };
    // up 0.2 %: the order follows at once to 3 % under the new price
    m.on_trade(m.now + 100, 100.2, 1.0);
    let mv = b.step(&s, &m, &env(&m), &[o], &[]).into_iter().find_map(|c| if let Cmd::Move { price, .. } = c { Some(price) } else { None }).expect("moved up");
    assert!((mv - 100.2 * 0.97).abs() < 1e-9);
    // down 0.25 %: follows down too
    let o2 = OrderView { id: 1, price: mv, placed: m.now };
    m.on_trade(m.now + 100, 99.95, 1.0);
    assert!(b.step(&s, &m, &env(&m), &[o2], &[]).iter().any(|c| matches!(c, Cmd::Move { .. })), "moved down");
    // a move smaller than the step: stays
    let o3 = OrderView { id: 1, price: 99.95 * 0.97, placed: m.now };
    m.on_trade(m.now + 100, 99.97, 1.0);
    assert!(!b.step(&s, &m, &env(&m), &[o3], &[]).iter().any(|c| matches!(c, Cmd::Move { .. })), "within the step");
}

#[test]
fn zones_rest_an_order_in_the_support_and_cancel_it_when_the_zone_breaks() {
    use strategy_core::patterns::{PatSum, Zone, SRC_LEVELS};
    let z = |lo: f64, hi: f64, score: u8| Zone { lo, hi, score, n: 2, src: SRC_LEVELS, tfs: 3, name: "support", target: None, stop: None, flip: false };
    let sum = PatSum { at: 1, zones: vec![z(100.0, 100.5, 80), z(106.0, 106.5, 75)], fig: 0.0, brk: 0.0 };
    let s = strat("zones", r#""zn_dist_max": 5, "order_size": 10, "auto_cancel_s": 3600, "next_detect_s": 0"#);
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 10, 1.0, |_| 104.0);
    let mut b = Bot::new();
    let cmds = b.step(&s, &m, &Env { ctx: Ctx { btc: None, now: m.now, zones: Some(&sum) }, ..Default::default() }, &[], &[]);
    let (price, tp, sl) = cmds.iter().find_map(|c| if let Cmd::Buy { price, tp, sl, .. } = c { Some((*price, *tp, *sl)) } else { None }).expect("an order in the zone");
    assert!((price - 100.35).abs() < 1e-9, "30 % into the zone from its top: {price}");
    assert!((sl.unwrap() - 99.7).abs() < 1e-9, "0.3 % under the zone");
    assert!((tp.unwrap() - 106.0 * 0.9985).abs() < 1e-9, "before the next zone above");
    // a poor reward / risk: no order
    let tight = PatSum { zones: vec![z(100.0, 100.5, 80), z(101.2, 101.5, 75)], ..sum.clone() };
    let s2 = strat("zones", r#""zn_dist_max": 5"#);
    assert!(!Bot::new().step(&s2, &m, &Env { ctx: Ctx { btc: None, now: m.now, zones: Some(&tight) }, ..Default::default() }, &[], &[]).iter().any(|c| matches!(c, Cmd::Buy { .. })));
    // the zone disappears: the order goes
    let o = OrderView { id: 7, price, placed: m.now };
    let gone = PatSum { zones: vec![z(106.0, 106.5, 75)], ..sum.clone() };
    let c = b.step(&s, &m, &Env { ctx: Ctx { btc: None, now: m.now, zones: Some(&gone) }, ..Default::default() }, &[o], &[]);
    assert!(c.iter().any(|c| matches!(c, Cmd::Cancel { order: 7, why: "zone_gone" })), "{c:?}");
    // a new order, then the price falls through the stop: cancelled as broken
    let mut b = Bot::new();
    b.step(&s, &m, &Env { ctx: Ctx { btc: None, now: m.now, zones: Some(&sum) }, ..Default::default() }, &[], &[]);
    m.on_trade(m.now + 100, 99.5, 1.0);
    let c = b.step(&s, &m, &Env { ctx: Ctx { btc: None, now: m.now, zones: Some(&sum) }, ..Default::default() }, &[o], &[]);
    assert!(c.iter().any(|c| matches!(c, Cmd::Cancel { order: 7, why: "zone_broken" })), "{c:?}");
}

#[test]
fn the_ai_preset_bundle_loads_completely() {
    // owner 2026-11-29/30: strategies × 2 market regimes (↑ rising, = calm) + mirrored shorts (↓ falling, a folder of
    // their own; on spot a short is only a signal), each on 3 filters: its own, the regime's and one common extra.
    // v4 (2026-12-03): top / activity / volumes removed (73 left); «Паттерн», «Дельта», «Падение» get the new exit and
    // a copy for small coins (22 «мал.об.», longs only)
    let text = include_str!("../../../src/ai-presets.json");
    let j = strategy_core::json::parse(text).unwrap();
    let strats = j.arr("strategies");
    assert_eq!(strats.len(), 439);
    let fl = j.get("filters").cloned().expect("filters");
    let parsed = strategy_core::scan::parse_filters(&strategy_core::json::to_string(&fl)).unwrap();
    assert_eq!(parsed.len(), 184);
    let mut ids = std::collections::BTreeSet::new();
    let mut regimes = std::collections::BTreeMap::new();
    for x in strats {
        let s = TickStrategy::from_json(x).unwrap_or_else(|e| panic!("{:?}: {e}", x.str("id")));
        // 2026-12-06: «[маржа] …» / «[перп] …» copies of delta / drop / waves / pump for Kraken margin and perpetuals
        let mk = s.text("market");
        assert_eq!(mk != "spot", s.id.ends_with("-mg") || s.id.ends_with("-pf"), "{}", s.id);
        if mk != "spot" {
            assert!(["delta", "drop", "waves", "pump"].contains(&s.ty.as_str()) && s.num("leverage") == 0.0, "{}", s.id);
            assert_eq!(mk == "margin", s.name.starts_with("[маржа] ") && s.id.ends_with("-mg"), "{}", s.id);
        }
        let name = s.name.trim_start_matches("[маржа] ").trim_start_matches("[перп] ");
        assert!(["ИИ ↑ (", "ИИ = (", "ИИ ↓ шорт (", "ИИ ↑ мал.об. (", "ИИ = мал.об. ("].iter().any(|p| name.starts_with(p)), "{}", s.name);
        assert!(!["top", "activity", "volumes"].contains(&s.ty.as_str()), "{}: a removed type", s.id);
        // the new exit: stop 0.8 % / take 3.5 % (small coins 1 / 4), no trailing, out after 3 h
        let fam = s.id.trim_start_matches("ai-").split('-').find(|w| !["up", "flat", "sh", "low"].contains(w)).unwrap_or("").to_string();
        if ["pat", "delta", "drop"].contains(&fam.as_str()) {
            let low = s.id.contains("-low-");
            assert_eq!((s.num("stop_pct"), s.num("sell_pct"), s.num("time_stop_s"), s.num("trailing_pct"), s.flag("use_target")),
                (if low { 1.0 } else { 0.8 }, if low { 4.0 } else { 3.5 }, 10_800.0, 0.0, false), "{}", s.id);
        }
        assert!(s.name.chars().count() <= 80);
        assert!(ids.insert(s.id.clone()));
        let reg = s.id.split('-').nth(1).unwrap().to_string();
        if mk == "spot" { *regimes.entry(reg.clone()).or_insert(0) += 1; }
        assert_eq!(s.short(), reg == "sh", "{}", s.id);
        let (_, saved) = s.gate().expect("every preset has its filters");
        assert_eq!(saved.len(), 3, "{}", s.id);
        assert_eq!(saved[1], match reg.as_str() { "up" => "ai-c-up", "flat" => "ai-c-flat", _ => "ai-c-down" });
        assert!(saved[2].starts_with("ai-c-"));
        for f in &saved { assert!(parsed.iter().any(|x| &x.id == f), "{}: filter {f}", s.id); }
        if s.ty == "zones" { assert!(!s.flag("flt_cancel"), "zones cancel by their own zone, not by the filter edge"); }
        for k in x.get("p").map(|p| if let strategy_core::json::Json::Obj(m) = p { m.keys().cloned().collect::<Vec<_>>() } else { vec![] }).unwrap_or_default() {
            assert!(s.p.contains_key(k.as_str()), "{}: {k}", s.id);
        }
    }
    assert_eq!(regimes.values().copied().collect::<Vec<_>>(), vec![95, 73, 95]);
    // small coins: $200 K – 5 M a day; the others from $100 K (v4.1: the $5 M floor went)
    let vol = |id: &str| parsed.iter().find(|f| f.id == id).unwrap().conds.iter().filter(|c| c.field == "vol24").map(|c| (c.gt, c.value)).collect::<Vec<_>>();
    assert_eq!(vol("ai-low-pat-14"), vec![(true, 200_000.0), (false, 5_000_000.0)]);
    assert_eq!(vol("ai-pat-14"), vec![(true, 100_000.0)]);
    assert_eq!(vol("ai-zone-04"), vec![(true, 100_000.0)]);
    for f in &parsed { assert!(!f.conds.is_empty(), "{}: conditions dropped", f.id); }
    // a short's own filter is the long one turned over
    let long = parsed.iter().find(|f| f.id == "ai-drop-a").unwrap();
    let short = parsed.iter().find(|f| f.id == "ai-sh-drop-a").unwrap();
    assert_eq!(long.conds.len(), short.conds.len());
    let bsh = |f: &strategy_core::scan::Filter| f.conds.iter().find(|c| c.field == "bsh1m").map(|c| (c.gt, c.value)).unwrap();
    assert_eq!(bsh(long), (true, 55.0));
    assert_eq!(bsh(short), (false, 45.0));
    // the old set goes away
    assert_eq!(j.arr("retire").len(), 138);
    assert!(j.arr("retire").iter().all(|x| matches!(x, strategy_core::json::Json::Str(s) if s.starts_with("ai-") && !ids.contains(s))));
}

// margin / perp shorts (owner 2026-12-06): trailing follows the lowest price, the target is raised toward the entry
#[test]
fn bot_manages_short_positions() {
    let s = strat("top", r#""trailing_pct": 1, "trailing_from": 0.5, "price_down_s": 60, "price_down_pct": 0.5, "price_down_min": 0, "market": "perp""#);
    assert_eq!((s.text("market"), s.num("leverage")), ("perp", 0.0));
    let mut m = TickMarket::new("X-USD");
    feed(&mut m, T0, 20, 1.0, |_| 98.0);
    let env = Env { ctx: Ctx { btc: None, now: m.now, zones: None }, can_short: true, ..Default::default() };
    let pos = PosView { id: 7, entry: 100.0, opened: m.now - 125_000, tp: Some(97.0), sl: Some(102.0), short: true };
    let cmds = Bot::new().step(&s, &m, &env, &[], &[pos]);
    let exit = cmds.iter().find_map(|c| if let Cmd::SetExit { tp, sl, .. } = c { Some((*tp, *sl)) } else { None }).unwrap();
    assert!((exit.1.unwrap() - 98.0 * 1.01).abs() < 1e-9, "trailing 1 % above the 98 low");
    assert!((exit.0.unwrap() - 98.0).abs() < 1e-9, "two 60 s steps raise the target by 2 × 0.5 %");
}
