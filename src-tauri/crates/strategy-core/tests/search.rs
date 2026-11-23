use domain_types::Decimal;
use strategy_core::backtest::Candle;
use strategy_core::schema::Strategy;
use strategy_core::backtest::FuturesSpec;
use strategy_core::search::{near, pick, run_all, score, variants, PairData, Part, Rules, Score, EXITS, EXITS_FUTURES};

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }

/// 60 days of 5-minute candles: a slow up trend with noisy swings (deterministic).
fn candles(days: i64) -> Vec<Candle> {
    let n = days * 288;
    let mut seed: u64 = 7;
    let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 10_000) as f64 / 10_000.0 - 0.5 };
    let mut p = 60_000.0f64;
    (0..n).map(|i| {
        let o = p;
        p *= 1.0 + rnd() * 0.006 + 0.00002 + (i as f64 / 300.0).sin() * 0.0006;
        let (h, l) = (o.max(p) * (1.0 + rnd().abs() * 0.002), o.min(p) * (1.0 - rnd().abs() * 0.002));
        let f = |x: f64| d(&format!("{x:.2}"));
        Candle { start_ms: 1_700_000_000_000 + i * 300_000, len_ms: 300_000, open: f(o), high: f(h), low: f(l), close: f(p), volume: f(5.0 + rnd().abs() * 20.0) }
    }).collect()
}

#[test]
fn every_variant_is_a_valid_candle_strategy() {
    let v = variants(false);
    assert!(v.len() >= 200, "{}", v.len());
    assert_eq!(v.len() % EXITS.len(), 0);
    for x in &v {
        let s = Strategy::parse(&x.json).unwrap_or_else(|e| panic!("{}: {e}", x.json));
        assert!(!s.needs_ticks() && !s.needs_book(), "{}", x.family);
        assert!(!s.short, "no shorts on spot");
        assert!(s.tp_pct.unwrap() > 1.8, "TP must beat the round-trip fees");
    }
    assert!(v.iter().any(|x| x.tf == 3600), "spot gets hourly rules");
    let f = variants(true);
    assert_eq!(f.len() % EXITS_FUTURES.len(), 0);
    let shorts = f.iter().filter(|x| Strategy::parse(&x.json).unwrap().short).count();
    assert!(shorts * 3 > f.len(), "about half the futures variants are shorts: {shorts} of {}", f.len());
}

#[test]
fn search_scores_train_and_check_parts_and_is_fast_enough() {
    let c = candles(60);
    let split = c[c.len() * 2 / 3].start_ms;
    let t0 = std::time::Instant::now();
    let v = variants(false);
    let some: Vec<_> = v.iter().step_by(EXITS.len()).collect();
    let scores: Vec<Score> = some.iter().filter_map(|x| score(x, "BTC-USD", &c, d("0.00000001"), d("0.01"), split, None)).collect();
    let per = t0.elapsed().as_secs_f64() / some.len() as f64;
    eprintln!("{} entry rules, {:.3} s per backtest of 60 days", some.len(), per);
    assert_eq!(scores.len(), some.len());
    assert!(scores.iter().any(|s| s.all().trades > 0), "some rule trades on a noisy trend");
    assert!(per < 3.0, "{per}");
}

#[test]
fn pick_needs_profit_in_both_parts_and_differs_by_family_and_pair() {
    let mk = |fam: &'static str, pair: &str, tr: (usize, usize, f64), ck: (usize, usize, f64)| Score {
        variant: strategy_core::search::Variant { family: fam, tf: 300, json: String::new() }, product: pair.into(),
        train: Part { trades: tr.0, wins: tr.1, net: tr.2, ret: tr.2 }, check: Part { trades: ck.0, wins: ck.1, net: ck.2, ret: ck.2 } };
    let all = vec![
        mk("a", "BTC-USD", (20, 16, 30.0), (8, 6, 10.0)),   // passes: 80 % / 75 %, profit both
        mk("a", "BTC-USD", (20, 16, 20.0), (8, 6, 5.0)),    // same family + pair: skipped
        mk("b", "BTC-USD", (20, 18, -5.0), (8, 7, 3.0)),    // 90 % wins but loses money: no
        mk("c", "ETH-USD", (20, 15, 9.0), (8, 4, 2.0)),     // check part 50 %: no
        mk("d", "SOL-USD", (20, 14, 50.0), (6, 5, 9.0)),    // passes, best
    ];
    let p = pick(all.clone(), &Rules::default(), 5);
    assert_eq!(p.iter().map(|s| s.variant.family).collect::<Vec<_>>(), vec!["d", "a"]);
    let n = near(&all, &Rules::default(), 3);
    assert_eq!(n[0].variant.family, "c", "profitable miss first");
}

#[test]
fn run_all_tests_every_variant_on_every_pair_in_parallel() {
    let c = candles(20);
    let data = vec![
        PairData { product: "BTC-USD".into(), base_inc: d("0.00000001"), quote_inc: d("0.01"), candles: c.clone(), futures: None },
        PairData { product: "BIP-20DEC30-CDE".into(), base_inc: d("1"), quote_inc: d("5"), candles: c, futures: Some(FuturesSpec::coinbase_us(0.01)) },
    ];
    let seen = std::sync::Mutex::new(0usize);
    let all = run_all(&data, &|n, total, _| { let mut s = seen.lock().unwrap(); *s = (*s).max(n); assert!(n <= total); });
    assert_eq!(all.len(), variants(false).len() + variants(true).len());
    assert!(all.iter().any(|s| s.product.ends_with("-CDE") && Strategy::parse(&s.variant.json).unwrap().short && s.all().trades > 0), "futures shorts trade");
    assert_eq!(*seen.lock().unwrap(), all.len());
}
