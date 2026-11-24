use strategy_core::indicators::Bar;
use strategy_core::{Action, LiveRun, Strategy};

const H: i64 = 3_600_000;

/// Own indicators written as formulas (the built-in ones were removed).
const EMA: &str = r#"{"id":"ema","name":"EMA","params":[{"name":"n","default":20}],"lines":[{"name":"value","formula":"ema(close, n)"}],"price_scale":true}"#;
const RSI: &str = r#"{"id":"rsi","name":"RSI","params":[{"name":"n","default":14}],"lines":[{"name":"up","formula":"max(change(close), 0)"},{"name":"dn","formula":"max(-change(close), 0)"},{"name":"value","formula":"if(rma(dn, n) == 0, 100, 100 - 100 / (1 + rma(up, n) / rma(dn, n)))"}]}"#;

#[test]
fn live_run_warms_up_from_candles_then_decides_on_live_trades() {
    let s = Strategy::parse(&r#"{"id":"trend","entry":{"mode":"all","conds":[{"f":"price","tf":3600,"out":"last","op":">","rhs":{"f":"ema","tf":3600,"n":5}}]},
        "exit":{"mode":"any","conds":[{"f":"price","tf":3600,"out":"last","op":"<","rhs":{"f":"ema","tf":3600,"n":5}}]},
        "size_quote":"50","tp_pct":3,"sl_pct":1,"max_positions":1,"cooldown_s":60,"indicators":[EMA]}"#.replace("EMA", EMA)).unwrap();
    let mut r = LiveRun::new(s, "BTC-USD");
    assert_eq!(r.warmup(), vec![(3600, 3 * 5 + 2 + 5)]);
    // 30 rising hourly candles, all closed
    let bars: Vec<Bar> = (0..30).map(|i| { let c = 100.0 + i as f64; Bar { start: i * H, o: c - 1.0, h: c + 0.5, l: c - 1.5, c, v: 10.0, ..Default::default() } }).collect();
    r.seed(3600, H, &bars);
    let now = 30 * H + 60_000;
    assert_eq!(r.decide(now, 0, 0), vec![Action::Enter], "price above EMA right after warm-up");
    r.entered(now);
    assert!(r.decide(now + 1_000, 0, 0).is_empty(), "cooldown");
    assert!(r.decide(now + 120_000, 1, 0).is_empty(), "max positions reached");
    // a live trade far below the average: exit for the open position, no entry
    r.on_trade(now + 121_000, 90.0, 1.0);
    let d = r.decide(now + 122_000, 1, 0); assert_eq!(d, vec![Action::Exit], "last {:?}", r.last_price());
    assert!(r.decide(now + 122_500, 1, 0).is_empty(), "once per second");
    assert_eq!(r.signals, 3, "entry held at the first three checks (cooldown and max positions blocked two)");
}

#[test]
fn live_run_shows_which_condition_is_missing_and_the_lines_on_the_price_scale() {
    let s = Strategy::parse(&r#"{"id":"two","entry":{"mode":"all","conds":[{"f":"price","tf":3600,"out":"last","op":">","rhs":{"f":"ema","tf":3600,"n":5}},{"f":"rsi","tf":3600,"n":5,"out":"value","op":"<","value":30}]},"indicators":[EMA,RSI]}"#.replace("EMA", EMA).replace("RSI", RSI)).unwrap();
    let mut r = LiveRun::new(s, "BTC-USD");
    let bars: Vec<Bar> = (0..30).map(|i| { let c = 100.0 + i as f64; Bar { start: i * H, o: c - 1.0, h: c + 0.5, l: c - 1.5, c, v: 10.0, ..Default::default() } }).collect();
    r.seed(3600, H, &bars);
    assert!(r.decide(30 * H + 60_000, 0, 0).is_empty());
    let j = strategy_core::json::parse(&r.inspect(50)).unwrap();
    let conds = j.arr("conds");
    assert_eq!(conds.len(), 2);
    assert_eq!(conds[0].bool("ok"), Some(true), "price above EMA");
    assert_eq!(conds[1].bool("ok"), Some(false), "RSI is high in a steady rise: this trigger is missing");
    assert!(conds[1].num("lhs").unwrap() > 30.0);
    // EMA is drawn on the price chart, RSI is not
    let lines = j.arr("lines");
    assert_eq!(lines.len(), 1);
    assert_eq!((lines[0].str("f"), lines[0].str("name"), lines[0].str("out")), (Some("ema"), Some("EMA"), Some("value")));
    assert!(lines[0].arr("points").len() >= 20);
    assert_eq!(j.bool("entry_now"), Some(false));
}
