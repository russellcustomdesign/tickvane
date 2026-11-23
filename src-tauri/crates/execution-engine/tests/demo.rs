use domain_types::Decimal;
use execution_engine::*;

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }
fn lv(xs: &[(&str, &str)]) -> Levels { xs.iter().map(|(p, s)| (d(p), d(s))).collect() }
fn req(side: OrderSide, kind: OrderKind, size: &str) -> OrderRequest {
    OrderRequest { product: "BTC-USD".into(), side, kind, size: d(size), base_increment: d("0.00000001"), quote_increment: d("0.01") }
}
type Levels = Vec<(Decimal, Decimal)>;
fn book() -> (Levels, Levels) {
    (lv(&[("100.00", "1"), ("101.00", "2"), ("102.00", "5")]), lv(&[("99.00", "1"), ("98.00", "2"), ("97.00", "5")]))
}

#[test]
fn market_buy_walks_the_book_and_pays_taker_fee() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    let id = e.place(&req(OrderSide::Buy, OrderKind::Market, "2"), &a, &b, 1).unwrap();
    let o = e.closed_orders().iter().find(|o| o.id == id).unwrap();
    assert_eq!((o.status, o.filled, o.notional), (Status::Filled, d("2"), d("201")));
    assert_eq!(o.avg_price(), Some(d("100.5")));
    assert_eq!(o.fees, d("1.809"), "0.9 % of 201");
    assert_eq!(e.balance("USD"), d("9797.191"));
    assert_eq!(e.balance("BTC"), d("2"));
    assert_eq!(e.fills().len(), 2);
}

#[test]
fn market_order_beyond_the_shown_book_fills_what_it_can() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    let id = e.place(&req(OrderSide::Buy, OrderKind::Market, "20"), &a, &b, 1).unwrap();
    let o = e.closed_orders().iter().find(|o| o.id == id).unwrap();
    assert_eq!((o.filled, o.size, o.status), (d("8"), d("8"), Status::Filled));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &[], &b, 1), Err(Reject::NoLiquidity));
}

#[test]
fn rejects_without_funds_or_size() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    assert_eq!(e.place(&req(OrderSide::Sell, OrderKind::Market, "1"), &a, &b, 1), Err(Reject::InsufficientFunds), "no BTC yet");
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Limit(d("100")), "1000"), &a, &b, 1), Err(Reject::InsufficientFunds));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Market, "0.000000001"), &a, &b, 1), Err(Reject::SizeTooSmall));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Limit(d("0")), "1"), &a, &b, 1), Err(Reject::BadPrice));
    assert_eq!(e.version, 0, "rejections change nothing");
}

#[test]
fn resting_limit_holds_funds_waits_for_its_queue_and_fills_as_maker() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    // buy 1 at 98 (there is already 2 at 98 in the book ahead of us)
    let id = e.place(&req(OrderSide::Buy, OrderKind::Limit(d("98")), "1"), &a, &b, 1).unwrap();
    assert_eq!(e.open_orders().len(), 1);
    assert_eq!(e.hold("USD"), d("98.882"), "98 + 0.9 % fee reserve");
    assert_eq!(e.available("USD"), d("9901.118"));
    assert!(!e.on_trade("BTC-USD", d("98"), d("1.5"), 2), "1.5 traded, 0.5 still ahead");
    assert!(e.on_trade("BTC-USD", d("98"), d("0.8"), 3), "queue gone: 0.3 fills");
    assert_eq!(e.open_orders()[0].filled, d("0.3"));
    assert!(!e.on_trade("ETH-USD", d("1"), d("100"), 4), "other product");
    assert!(e.on_trade("BTC-USD", d("97.5"), d("5"), 5), "trades through: the rest fills at our price");
    let o = e.closed_orders().iter().find(|o| o.id == id).unwrap();
    assert_eq!((o.status, o.filled, o.avg_price()), (Status::Filled, d("1"), Some(d("98"))));
    assert_eq!(o.fees, d("0.49"), "maker 0.5 % of 98");
    assert_eq!(e.hold("USD"), Decimal::ZERO);
    assert_eq!(e.balance("USD"), d("9901.51"));
}

#[test]
fn crossing_limit_fills_part_now_and_rests_the_rest() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Limit(d("101")), "4"), &a, &b, 1).unwrap();
    let o = &e.open_orders()[0];
    assert_eq!(o.filled, d("3"), "1 @100 + 2 @101 as taker; 1 rests at 101");
    assert_eq!(o.remaining(), d("1"));
}

#[test]
fn sell_realizes_profit_at_average_cost_and_cancel_releases_hold() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 1).unwrap(); // cost 100 + 0.9
    let sid = e.place(&req(OrderSide::Sell, OrderKind::Limit(d("110")), "1"), &a, &b, 2).unwrap();
    assert_eq!(e.available("BTC"), Decimal::ZERO, "held by the sell order");
    e.cancel(sid).unwrap();
    assert_eq!(e.available("BTC"), d("1"));
    let hi = lv(&[("110", "1")]);
    e.place(&req(OrderSide::Sell, OrderKind::Market, "1"), &a, &hi, 3).unwrap(); // 110 − 0.99 fee
    let lot = e.lots().find(|(p, _)| p.as_str() == "BTC-USD").unwrap().1.clone();
    assert_eq!((lot.qty, lot.realized), (Decimal::ZERO, d("8.11")), "110 − 0.99 − 100.9");
    assert_eq!(e.cancel(999), Err(Reject::UnknownOrder));
}

#[test]
fn account_survives_save_and_load_and_reset_restores_start() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 1).unwrap();
    e.place(&req(OrderSide::Buy, OrderKind::Limit(d("97")), "0.5"), &a, &b, 2).unwrap();
    let text = persist::save(&e);
    let back = persist::load(&text).unwrap();
    assert_eq!(persist::save(&back), text);
    assert_eq!(back.open_orders().len(), 1);
    assert!(persist::load("garbage").is_err());
    let mut back = back;
    back.reset();
    assert_eq!((back.balance("USD"), back.open_orders().len(), back.fills().len()), (d("10000"), 0, 0));
    let j = state_json(&e);
    assert!(j.starts_with("{\"v\":1,\"start\":{\"asset\":\"USD\",\"amount\":\"10000\"}") && j.contains("\"open\":[{\"id\":2"));
}

#[test]
fn move_order_requeues_and_keeps_the_old_one_when_the_new_price_fails() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    let id = e.place(&req(OrderSide::Buy, OrderKind::Limit(d("98")), "1"), &a, &b, 1).unwrap();
    let inc = (d("0.00000001"), d("0.01"));
    let nid = e.move_order(id, d("97"), inc.0, inc.1, &a, &b, 2).unwrap();
    assert_ne!(nid, id);
    assert_eq!(e.open_orders().len(), 1);
    assert_eq!(e.open_orders()[0].kind, OrderKind::Limit(d("97")));
    assert_eq!(e.open_orders()[0].queue_ahead, d("5"), "queue at 97 is the book size there");
    // a price that would need more money than there is: the order stays at 97
    assert_eq!(e.move_order(nid, d("1000000"), inc.0, inc.1, &[], &b, 3), Err(Reject::InsufficientFunds));
    assert_eq!(e.open_orders()[0].id, nid);
    assert_eq!(e.move_order(12345, d("1"), inc.0, inc.1, &a, &b, 3), Err(Reject::UnknownOrder));
}

#[test]
fn panic_cancels_orders_and_sells_everything() {
    let mut e = Engine::default_demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1.5"), &a, &b, 1).unwrap();
    e.place(&req(OrderSide::Buy, OrderKind::Limit(d("90")), "1"), &a, &b, 2).unwrap();
    e.place(&req(OrderSide::Sell, OrderKind::Limit(d("120")), "0.5"), &a, &b, 3).unwrap();
    let sold = e.panic("BTC-USD", d("0.00000001"), d("0.01"), &b, 4).unwrap();
    assert!(sold.is_some());
    assert_eq!((e.open_orders().len(), e.balance("BTC")), (0, Decimal::ZERO));
    assert_eq!(e.panic("BTC-USD", d("0.00000001"), d("0.01"), &b, 5).unwrap(), None, "nothing left to sell");
}
