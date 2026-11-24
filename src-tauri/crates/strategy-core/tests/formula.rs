use strategy_core::formula::{builtins, parse, Def};
use strategy_core::indicators::Bar;
use strategy_core::json;
use strategy_core::Strategy;

fn bars(closes: &[f64]) -> Vec<Bar> {
    closes.iter().enumerate().map(|(i, c)| Bar { start: i as i64 * 60_000, o: c - 0.5, h: c + 1.0, l: c - 1.0, c: *c, v: 10.0 + i as f64, ..Default::default() }).collect()
}
fn def(t: &str) -> Def { Def::from_text(t).unwrap_or_else(|e| panic!("{t}: {e}")) }
fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

#[test]
fn moving_averages_windows_and_lags() {
    let b = bars(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let d = def(r#"{"id":"t","params":[{"name":"n","default":3}],"lines":[
        {"name":"s","formula":"sma(close, n)"},{"name":"e","formula":"ema(close, n)"},{"name":"w","formula":"wma(close, n)"},
        {"name":"hi","formula":"highest(high, n)"},{"name":"lo","formula":"lowest(low, 2)"},{"name":"sm","formula":"sum(close, n)"}]}"#);
    let all = d.compute_all(&[3.0], &b);
    let d3 = def(r#"{"id":"t3","lines":[{"name":"ch","formula":"change(close)"},{"name":"rf","formula":"ref(close, 2)"}]}"#);
    let more = d3.compute_all(&[], &b);
    assert!(all[0][1].is_nan() && close(all[0][2], 2.0) && close(all[0][5], 5.0), "sma {:?}", all[0]);
    // ema 3: seed = sma of the first 3 = 2, then k = 0.5: 3, 4, 5
    assert!(close(all[1][2], 2.0) && close(all[1][3], 3.0) && close(all[1][5], 5.0), "ema {:?}", all[1]);
    // wma 3 at i=2: (1·1 + 2·2 + 3·3) / 6
    assert!(close(all[2][2], 14.0 / 6.0));
    assert!(close(all[3][5], 7.0) && close(all[4][5], 4.0) && close(all[5][5], 15.0));
    assert!(more[0][0].is_nan() && close(more[0][3], 1.0));
    assert!(more[1][1].is_nan() && close(more[1][4], 3.0));
    // the window may be a parameter expression
    let d2 = def(r#"{"id":"t2","params":[{"name":"n","default":2}],"lines":[{"name":"v","formula":"sma(close, n * 2 - 1)"}]}"#);
    assert!(close(d2.compute(&[2.0], 0, &b)[2], 2.0));
}

#[test]
fn rsi_and_bollinger_written_as_formulas() {
    let rsi = def(r#"{"id":"rsi","params":[{"name":"n","default":14}],"lines":[
        {"name":"up","formula":"max(change(close), 0)"},{"name":"dn","formula":"max(-change(close), 0)"},
        {"name":"value","formula":"if(rma(dn, n) == 0, 100, 100 - 100 / (1 + rma(up, n) / rma(dn, n)))"}]}"#);
    let rising = bars(&(0..40).map(|i| 100.0 + i as f64).collect::<Vec<_>>());
    assert!(close(*rsi.compute(&[14.0], 2, &rising).last().unwrap(), 100.0));
    let zig: Vec<f64> = (0..60).map(|i| if i % 2 == 0 { 100.0 } else { 101.0 }).collect();
    let v = *rsi.compute(&[14.0], 2, &bars(&zig)).last().unwrap();
    assert!((v - 50.0).abs() < 5.0, "equal ups and downs ≈ 50: {v}");
    let bb = def(r#"{"id":"bb","params":[{"name":"n","default":20},{"name":"k","default":2}],"lines":[
        {"name":"mid","formula":"sma(close, n)"},{"name":"upper","formula":"mid + k * stdev(close, n)"},{"name":"lower","formula":"mid - k * stdev(close, n)"}],"price_scale":true}"#);
    let all = bb.compute_all(&[4.0, 2.0], &bars(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]));
    // last 4: 5 5 7 9 → mean 6.5, population sd √(1.5²·2 + .5² + 2.5²)/2 = √3.75·…
    let sd = ((1.5f64.powi(2) * 2.0 + 0.25 + 6.25) / 4.0).sqrt();
    assert!(close(all[0][7], 6.5) && close(all[1][7], 6.5 + 2.0 * sd) && close(all[2][7], 6.5 - 2.0 * sd));
    assert!(bb.price_scale && !rsi.price_scale);
    // warm-up: rma 14 settles over ~3 windows, change adds a bar
    assert_eq!(rsi.warmup(&[14.0], 2), 1 + 42 + 2);
    assert_eq!(bb.warmup(&[20.0, 2.0], 1), 20 + 2);
}

#[test]
fn logic_division_and_empty_values() {
    let b = bars(&[1.0, 2.0, 0.0, 4.0]);
    let d = def(r#"{"id":"x","lines":[{"name":"a","formula":"close > 1 and not (close == 4)"},{"name":"b","formula":"1 / close"},
        {"name":"c","formula":"nz(ref(close, 1), -1)"},{"name":"d","formula":"-close ^ 2 + 2 * 3"},{"name":"e","formula":"close >= 2 || volume < 10.5"}]}"#);
    let a = d.compute_all(&[], &b);
    assert_eq!(a[0], vec![0.0, 1.0, 0.0, 0.0]);
    assert!(a[1][2].is_nan(), "division by zero is empty, not infinity");
    assert_eq!(a[2], vec![-1.0, 1.0, 2.0, 0.0]);
    assert!(close(a[3][1], -4.0 + 6.0), "-x^2 = -(x²) as in maths: {:?}", a[3]);
    assert!(close(d.compute(&[], 3, &bars(&[2.0]))[0], 2.0));
    let half = def(r#"{"id":"h","lines":[{"name":"a","formula":"2 ^ -1"}]}"#);
    assert!(close(half.compute(&[], 0, &b)[0], 0.5));
    assert_eq!(a[4], vec![1.0, 1.0, 0.0, 1.0]);
}

#[test]
fn errors_say_what_and_where() {
    let p = vec!["n".to_string()];
    let e = parse("sma(close, n) + foo(close)", &p, &[]).unwrap_err();
    assert_eq!((e.pos, e.msg.as_str()), (16, "unknown function foo"));
    assert!(parse("sma(close, close)", &p, &[]).unwrap_err().msg.contains("window must be a number or parameter"));
    assert!(parse("sma(close)", &p, &[]).unwrap_err().msg.contains("takes 2 argument"));
    assert_eq!(parse("close +", &p, &[]).unwrap_err().msg, "formula ends too early");
    assert!(parse("(close", &p, &[]).unwrap_err().msg.contains("')' expected"));
    assert!(parse("close close", &p, &[]).unwrap_err().msg.contains("unexpected text"));
    assert!(parse("close # 2", &p, &[]).unwrap_err().msg.contains("unexpected character"));
    assert!(parse("", &p, &[]).is_err());
    assert!(parse(&"(".repeat(60), &p, &[]).is_err(), "deep nesting refused");
    // a line may use earlier lines only; names must not clash
    let later = Def::from_text(r#"{"id":"x","lines":[{"name":"a","formula":"b + 1"},{"name":"b","formula":"close"}]}"#).unwrap_err();
    assert_eq!((later.line, later.msg.as_str()), (Some(0), "unknown name b"));
    for (bad, why) in [
        (r#"{"id":"price","lines":[{"name":"a","formula":"close"}]}"#, "indicator id"),
        (r#"{"id":"x","params":[{"name":"close","default":1}],"lines":[{"name":"a","formula":"close"}]}"#, "parameter 'close'"),
        (r#"{"id":"x","params":[{"name":"n","default":1}],"lines":[{"name":"n","formula":"close"}]}"#, "line name 'n'"),
        (r#"{"id":"x","lines":[]}"#, "at least one line"),
    ] {
        let e = Def::from_text(bad).unwrap_err();
        assert!(e.to_string().contains(why), "{bad} → {e}");
    }
}

#[test]
fn a_strategy_carries_its_indicators_and_round_trips() {
    let s = Strategy::parse(r#"{"id":"mine","entry":{"mode":"all","conds":[
        {"f":"my_ma","tf":900,"len":30,"out":"line","op":"cross_up","value":0,"rhs":{"f":"price","tf":900,"out":"close"}}]},
        "indicators":[{"id":"my_ma","name":"Моя средняя","description":"тест","params":[{"name":"len","default":20}],"lines":[{"name":"line","formula":"(sma(close, len) + ema(close, len)) / 2"}],"price_scale":true}]}"#).unwrap();
    assert_eq!(s.indicators.len(), 1);
    let i = s.inds().next().unwrap();
    assert_eq!((i.tf, i.p[0], i.out_name(&s.indicators).as_str()), (900, 30.0, "line"));
    let again = Strategy::parse(&s.to_json()).unwrap();
    assert_eq!(again, s);
    assert!(json::parse(&s.to_json()).unwrap().arr("indicators")[0].str("name") == Some("Моя средняя"));
    // an id the strategy does not define
    let e = Strategy::parse(r#"{"id":"x","entry":{"conds":[{"f":"rsi","tf":300,"op":">","value":1}]}}"#).unwrap_err();
    assert!(e.contains("unknown indicator: rsi"), "{e}");
    let e = Strategy::parse(r#"{"id":"x","entry":{"conds":[{"f":"my","tf":300,"out":"zz","op":">","value":1}]},"indicators":[{"id":"my","lines":[{"name":"a","formula":"close"}]}]}"#).unwrap_err();
    assert!(e.contains("unknown line zz"), "{e}");
    assert!(builtins().is_empty(), "no built-in indicators yet (owner)");
}
