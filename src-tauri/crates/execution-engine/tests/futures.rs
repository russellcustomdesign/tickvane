// Demo futures: shorts, leverage, margin, liquidation (BTC PERP-like: price step 5 USD, contract 0.01 BTC).
use domain_types::Decimal;
use execution_engine::*;

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }
type Levels = Vec<(Decimal, Decimal)>;
fn lv(xs: &[(&str, &str)]) -> Levels { xs.iter().map(|(p, s)| (d(p), d(s))).collect() }
const P: &str = "BIP-20DEC30-CDE";
fn book() -> (Levels, Levels) { (lv(&[("60005", "10"), ("60010", "20")]), lv(&[("60000", "10"), ("59995", "20")])) }
fn demo() -> Engine { let mut e = Engine::default_demo(); e.risk.dup_ms = 0; e }
fn fut(side: OrderSide, kind: OrderKind, size: &str, lev: u32) -> OrderRequest {
    let mut r = OrderRequest::new(P, side, kind, d(size), d("1"), d("5"));
    r.fut = Some(FutTerms { lev, contract: d("0.01") });
    r
}

#[test]
fn market_short_takes_margin_and_closing_returns_it_with_the_result() {
    let mut e = demo();
    let (a, b) = book();
    e.place(&fut(OrderSide::Sell, OrderKind::Market, "2", 5), &a, &b, 1).unwrap();
    let p = e.positions()[0].clone();
    let f = p.fut.clone().unwrap();
    assert!(f.short);
    assert_eq!((p.qty, p.entry(), f.margin, f.lev), (d("2"), Some(d("60000")), d("240"), 5));
    // value 1200: fee 0.02 % = 0.24 + 2 × 0.15
    assert_eq!(p.cost, d("0.54"));
    assert_eq!(e.balance("USD"), d("9759.46"));
    assert_eq!(e.margin_used(), d("240"));
    assert_eq!(futures::liq_price(&p), Some(d("70800")), "60000 × (1 + 0.9 / 5)");
    // close: buy from the asks at 60005 → a loss of 5 × 2 × 0.01
    e.close_position_book(p.id, d("1"), d("5"), &a, &b, 2, "close").unwrap();
    assert!(e.positions().is_empty());
    let c = e.closed_positions().last().unwrap();
    assert!(c.short);
    assert_eq!((c.entry, c.exit), (d("60000"), d("60005")));
    assert_eq!(c.realized, d("-1.18002"), "−0.1 result − 0.54 entry fee − 0.54002 exit fee");
    assert_eq!(e.balance("USD"), d("9998.81998"));
    assert_eq!(e.margin_used(), d("0"));
}

#[test]
fn long_tp_sl_and_liquidation() {
    let mut e = demo();
    let (a, b) = book();
    let mut r = fut(OrderSide::Buy, OrderKind::Market, "1", 10);
    r.tp_pct = Some(d("0.01"));
    r.sl_pct = Some(d("0.02"));
    e.place(&r, &a, &b, 1).unwrap();
    let p = e.positions()[0].clone();
    assert_eq!((p.entry(), p.tp, p.sl), (Some(d("60005")), Some(d("60605.05")), Some(d("58804.9"))));
    assert_eq!(futures::liq_price(&p), Some(d("54604.55")));
    assert!(e.needs_triggers(P));
    assert!(!e.trigger_due(P, d("59000")));
    assert!(e.trigger_due(P, d("58800")));
    // the stop comes before liquidation
    let low = lv(&[("58800", "10")]);
    assert_eq!(e.check_triggers_book(P, d("58800"), d("1"), d("5"), &a, &low, 2), 1);
    assert_eq!(e.closed_positions().last().unwrap().reason, "sl");
    // without a stop, a long at 10× is liquidated 9 % below its entry
    e.place(&fut(OrderSide::Buy, OrderKind::Market, "1", 10), &a, &b, 3).unwrap();
    let crash = lv(&[("54600", "10")]);
    assert_eq!(e.check_triggers_book(P, d("54600"), d("1"), d("5"), &a, &crash, 4), 1);
    assert_eq!(e.closed_positions().last().unwrap().reason, "liq");
}

#[test]
fn short_tp_is_below_and_sl_above() {
    let mut e = demo();
    let (a, b) = book();
    let mut r = fut(OrderSide::Sell, OrderKind::Market, "1", 5);
    r.tp_pct = Some(d("0.01"));
    r.sl_pct = Some(d("0.005"));
    e.place(&r, &a, &b, 1).unwrap();
    let p = &e.positions()[0];
    assert_eq!((p.tp, p.sl), (Some(d("59400")), Some(d("60300"))));
    let up = lv(&[("60310", "10")]);
    assert_eq!(e.check_triggers_book(P, d("60310"), d("1"), d("5"), &up, &b, 2), 1);
    let c = e.closed_positions().last().unwrap();
    assert_eq!((c.reason.as_str(), c.exit), ("sl", d("60310")));
}

#[test]
fn resting_short_holds_margin_and_fills_on_trades_through() {
    let mut e = demo();
    let (a, b) = book();
    e.place(&fut(OrderSide::Sell, OrderKind::Limit(d("60100")), "3", 5), &a, &b, 1).unwrap();
    assert_eq!(e.open_orders().len(), 1);
    // margin 60100 × 3 × 0.01 / 5 = 360.6 + fee 0.36060 + 0.45
    assert_eq!(e.available("USD"), d("9638.5894"), "margin 360.6 + fee 0.3606 + 0.45");
    assert!(e.on_trade(P, d("60105"), d("5"), 2));
    assert!(e.open_orders().is_empty());
    let p = &e.positions()[0];
    assert!(p.is_short());
    assert_eq!((p.qty, p.entry()), (d("3"), Some(d("60100"))));
}

#[test]
fn a_buy_closes_shorts_first_then_opens_a_long() {
    let mut e = demo();
    let (a, b) = book();
    e.place(&fut(OrderSide::Sell, OrderKind::Market, "2", 5), &a, &b, 1).unwrap();
    e.place(&fut(OrderSide::Buy, OrderKind::Market, "5", 5), &a, &b, 2).unwrap();
    assert_eq!(e.closed_positions().len(), 1);
    assert!(e.closed_positions()[0].short);
    let p = &e.positions()[0];
    assert!(!p.is_short());
    assert_eq!(p.qty, d("3"));
}

#[test]
fn not_enough_money_for_the_margin_is_refused() {
    let mut e = demo();
    let (a, b) = book();
    // 20 contracts at 60010 × 0.01 = 12 002 of value: at 1× more than the 10 000 account
    assert_eq!(e.place(&fut(OrderSide::Buy, OrderKind::Limit(d("60010")), "20", 1), &a, &b, 1), Err(Reject::InsufficientFunds));
    assert!(e.place(&fut(OrderSide::Buy, OrderKind::Limit(d("60010")), "20", 5), &a, &b, 1).is_ok());
}

#[test]
fn panic_closes_longs_and_shorts_of_the_pair() {
    let mut e = demo();
    let (a, b) = book();
    e.merge_positions = false;
    e.place(&fut(OrderSide::Sell, OrderKind::Market, "1", 5), &a, &b, 1).unwrap();
    e.place(&fut(OrderSide::Sell, OrderKind::Limit(d("61000")), "1", 5), &a, &b, 1).unwrap();
    e.panic_book(P, d("1"), d("5"), &a, &b, 2).unwrap();
    assert!(e.positions().is_empty());
    assert!(e.open_orders().is_empty());
    assert_eq!(e.closed_positions().last().unwrap().reason, "panic");
}

#[test]
fn futures_state_survives_save_and_load() {
    let mut e = demo();
    let (a, b) = book();
    e.place(&fut(OrderSide::Sell, OrderKind::Market, "2", 5), &a, &b, 1).unwrap();
    e.place(&fut(OrderSide::Buy, OrderKind::Limit(d("59000")), "1", 3), &a, &b, 1).unwrap();
    let back = persist::load(&persist::save(&e)).unwrap();
    assert_eq!(back.positions()[0].fut, e.positions()[0].fut);
    assert_eq!(back.open_orders()[0].fut, Some(FutTerms { lev: 3, contract: d("0.01") }));
    assert_eq!(back.available("USD"), e.available("USD"));
    let json = state_json(&back);
    assert!(json.contains("\"short\":true") && json.contains("\"liq\":\"70800\"") && json.contains("\"margin_used\":\"240\""));
}

// Kraken Futures demo (owner 2026-12-05): fees as shares of the value (0.02 % maker / 0.05 % taker), hourly funding
#[test]
fn kraken_rates_and_funding() {
    let mut e = demo();
    e.fut_rates = Some((d("0.0002"), d("0.0005")));
    let (a, b) = book();
    let usd0 = e.balance("USD");
    e.place(&fut(OrderSide::Buy, OrderKind::Market, "2", 5), &a, &b, 1).unwrap();
    let p = e.positions()[0].clone();
    let value = p.notional;
    // taker fee = value × 0.05 %, nothing per contract
    let fee = e.closed_orders()[0].fees;
    assert_eq!((value, fee), (d("1200.1"), d("0.60005")));
    // funding 0.001 %/h for 3 h on a long at mark 60 000: pays value × 0.00003
    let before = e.balance("USD");
    let paid = e.accrue_funding(P, d("0.00001"), d("60000"), d("3"), 2);
    assert_eq!(paid, d("0.036")); // 60000 × 2 × 0.01 × 0.00001 × 3
    assert_eq!(e.balance("USD"), before.sub(&d("0.036")).unwrap());
    assert_eq!(e.positions()[0].realized, d("-0.036"));
    // a short receives when the rate is positive
    let mut s = demo();
    s.place(&fut(OrderSide::Sell, OrderKind::Market, "1", 5), &a, &b, 1).unwrap();
    assert_eq!(s.accrue_funding(P, d("0.00001"), d("60000"), d("1"), 2), d("-0.006"));
    assert!(usd0 > d("0"));
}

// Kraken spot margin (owner 2026-12-05): spot trade fee + 0.02 % opening and 0.02 % per 4 h on the borrowed part
#[test]
fn kraken_margin_long_short() {
    let mut e = demo();
    e.fees = execution_engine::Fees { maker: d("0.0025"), taker: d("0.004") };
    e.margin_rates = Some((d("0.0002"), d("0.0002")));
    let (a, b) = book();
    let m = |side, size: &str| { let mut r = OrderRequest::new("BTC-USD", side, OrderKind::Market, d(size), d("0.0001"), d("0.01")); r.fut = Some(FutTerms { lev: 5, contract: d("1") }); r };
    let usd0 = e.balance("USD");
    // long 0.1 BTC at 60 005 ×5: value 6000.5, margin 1200.1, taker 0.4 % = 24.002, opening 0.02 % × 4800.4 = 0.96008
    e.place(&m(OrderSide::Buy, "0.1"), &a, &b, 1).unwrap();
    assert!(e.is_margin("BTC-USD") && !e.is_margin(P));
    assert_eq!(e.balance("USD"), usd0.sub(&d("1225.06208")).unwrap());
    let id = e.positions()[0].id;
    // two 4 h periods: 2 × 0.02 % × 4800.4 = 1.92016
    assert_eq!(e.margin_rollover(id, 2, 2), d("1.92016"));
    // close at 60 000: −0.5 price, fee 0.4 % × 6000 = 24
    e.place(&m(OrderSide::Sell, "0.1"), &a, &b, 3).unwrap();
    assert!(e.positions().is_empty());
    let r = e.closed_positions().last().unwrap().realized;
    assert_eq!(r, d("-0.5").sub(&d("24.002")).unwrap().sub(&d("0.96008")).unwrap().sub(&d("1.92016")).unwrap().sub(&d("24")).unwrap());
    // a short is a margin position too
    e.place(&m(OrderSide::Sell, "0.1"), &a, &b, 4).unwrap();
    assert!(e.positions()[0].is_short());
}
