use domain_types::Decimal;
use execution_engine::*;

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }
fn lv(xs: &[(&str, &str)]) -> Levels { xs.iter().map(|(p, s)| (d(p), d(s))).collect() }
fn req(side: OrderSide, kind: OrderKind, size: &str) -> OrderRequest {
    OrderRequest::new("BTC-USD", side, kind, d(size), d("0.00000001"), d("0.01"))
}
type Levels = Vec<(Decimal, Decimal)>;
/// Demo account without the double-click guard (tests place identical orders at the same instant).
fn demo() -> Engine { let mut e = Engine::default_demo(); e.risk.dup_ms = 0; e }

fn book() -> (Levels, Levels) {
    (lv(&[("100.00", "1"), ("101.00", "2"), ("102.00", "5")]), lv(&[("99.00", "1"), ("98.00", "2"), ("97.00", "5")]))
}

#[test]
fn market_buy_walks_the_book_and_pays_taker_fee() {
    let mut e = demo();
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
    let mut e = demo();
    let (a, b) = book();
    let id = e.place(&req(OrderSide::Buy, OrderKind::Market, "20"), &a, &b, 1).unwrap();
    let o = e.closed_orders().iter().find(|o| o.id == id).unwrap();
    assert_eq!((o.filled, o.size, o.status), (d("8"), d("8"), Status::Filled));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &[], &b, 1), Err(Reject::NoLiquidity));
}

#[test]
fn rejects_without_funds_or_size() {
    let mut e = demo();
    let (a, b) = book();
    assert_eq!(e.place(&req(OrderSide::Sell, OrderKind::Market, "1"), &a, &b, 1), Err(Reject::InsufficientFunds), "no BTC yet");
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Limit(d("100")), "1000"), &a, &b, 1), Err(Reject::InsufficientFunds));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Market, "0.000000001"), &a, &b, 1), Err(Reject::SizeTooSmall));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Limit(d("0")), "1"), &a, &b, 1), Err(Reject::BadPrice));
    assert_eq!(e.version, 0, "rejections change nothing");
}

#[test]
fn resting_limit_holds_funds_waits_for_its_queue_and_fills_as_maker() {
    let mut e = demo();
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
    let mut e = demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Limit(d("101")), "4"), &a, &b, 1).unwrap();
    let o = &e.open_orders()[0];
    assert_eq!(o.filled, d("3"), "1 @100 + 2 @101 as taker; 1 rests at 101");
    assert_eq!(o.remaining(), d("1"));
}

#[test]
fn sell_realizes_profit_at_average_cost_and_cancel_releases_hold() {
    let mut e = demo();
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
    let mut e = demo();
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
    let mut e = demo();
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
    let mut e = demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1.5"), &a, &b, 1).unwrap();
    e.place(&req(OrderSide::Buy, OrderKind::Limit(d("90")), "1"), &a, &b, 2).unwrap();
    e.place(&req(OrderSide::Sell, OrderKind::Limit(d("120")), "0.5"), &a, &b, 3).unwrap();
    let sold = e.panic("BTC-USD", d("0.00000001"), d("0.01"), &b, 4).unwrap();
    assert!(sold.is_some());
    assert_eq!((e.open_orders().len(), e.balance("BTC")), (0, Decimal::ZERO));
    assert_eq!(e.panic("BTC-USD", d("0.00000001"), d("0.01"), &b, 5).unwrap(), None, "nothing left to sell");
}

#[test]
fn every_buy_order_is_its_own_position_unless_merging() {
    let mut e = demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 1).unwrap(); // @100
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &lv(&[("110", "5")]), &b, 2).unwrap(); // @110
    assert_eq!(e.positions().len(), 2);
    assert_eq!((e.positions()[0].entry(), e.positions()[1].entry()), (Some(d("100")), Some(d("110"))));
    // close the second one only: its own P&L, the first stays
    let p2 = e.positions()[1].id;
    e.close_position(p2, d("0.00000001"), d("0.01"), &lv(&[("120", "5")]), 3, "close").unwrap();
    assert_eq!(e.positions().len(), 1);
    let c = &e.closed_positions()[0];
    assert_eq!((c.id, c.entry, c.exit, c.reason.as_str()), (p2, d("110"), d("120"), "close"));
    assert_eq!(c.realized, d("7.93"), "120 − 1.08 fee − (110 + 0.99 fee)");
    // merge on: the next buy joins the open position
    e.merge_positions = true;
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &lv(&[("120", "5")]), &b, 4).unwrap();
    assert_eq!(e.positions().len(), 1);
    assert_eq!((e.positions()[0].qty, e.positions()[0].entry()), (d("2"), Some(d("110"))));
}

#[test]
fn merge_on_demand_and_plain_sells_close_oldest_first() {
    let mut e = demo();
    let (a, b) = book();
    for _ in 0..3 { e.place(&req(OrderSide::Buy, OrderKind::Market, "0.5"), &a, &b, 1).unwrap(); }
    let ids: Vec<u64> = e.positions().iter().map(|p| p.id).collect();
    assert_eq!(e.merge(&ids[1..]).unwrap(), ids[1]);
    assert_eq!(e.positions().len(), 2);
    assert_eq!(e.positions()[1].qty, d("1"));
    assert_eq!(e.merge(&[ids[0]]), Err(Reject::UnknownPosition), "needs two");
    // a plain sell of 0.7 closes the oldest (0.5) and takes 0.2 from the next
    e.place(&req(OrderSide::Sell, OrderKind::Market, "0.7"), &a, &b, 2).unwrap();
    assert_eq!(e.positions().len(), 1);
    assert_eq!(e.positions()[0].qty, d("0.8"));
    assert_eq!(e.closed_positions().last().unwrap().id, ids[0]);
}

#[test]
fn tp_and_sl_from_the_order_and_triggers_close_at_market() {
    let mut e = demo();
    let (a, b) = book();
    let mut r = req(OrderSide::Buy, OrderKind::Market, "1");
    r.tp_pct = Some(d("0.05")); r.sl_pct = Some(d("0.02"));
    e.place(&r, &a, &b, 1).unwrap(); // entry 100 → TP 105, SL 98
    let p = e.positions()[0].clone();
    assert_eq!((p.tp, p.sl), (Some(d("105")), Some(d("98"))));
    let inc = (d("0.00000001"), d("0.01"));
    assert_eq!(e.check_triggers("BTC-USD", d("101"), inc.0, inc.1, &b, 2), 0);
    // moving the stop by hand, then the price falls through it
    e.set_tp_sl(p.id, None, Some(Some(d("99.5")))).unwrap();
    assert_eq!(e.set_tp_sl(p.id, Some(Some(d("-1"))), None), Err(Reject::BadPrice));
    assert_eq!(e.check_triggers("BTC-USD", d("99.4"), inc.0, inc.1, &lv(&[("99.4", "3")]), 3), 1);
    assert!(e.positions().is_empty());
    assert_eq!(e.closed_positions()[0].reason, "sl");
    assert_eq!(e.set_tp_sl(p.id, None, None), Err(Reject::UnknownPosition));
}

#[test]
fn positions_survive_save_and_load_and_old_files_get_one_position_per_pair() {
    let mut e = demo();
    let (a, b) = book();
    let mut r = req(OrderSide::Buy, OrderKind::Market, "1"); r.tp_pct = Some(d("0.1"));
    e.place(&r, &a, &b, 1).unwrap();
    e.place(&req(OrderSide::Buy, OrderKind::Limit(d("90")), "1"), &a, &b, 2).unwrap();
    e.merge_positions = true;
    let text = persist::save(&e);
    let back = persist::load(&text).unwrap();
    assert_eq!(persist::save(&back), text);
    assert!(back.merge_positions);
    // an account file from before positions: lot → one position
    let old = "tickvane-demo-account\t1\nnext\t3\nbal\tUSD\t9000\nbal\tBTC\t1\nlot\tBTC-USD\t1\t1000\t0\n";
    let o = persist::load(old).unwrap();
    assert_eq!((o.positions().len(), o.positions()[0].qty), (1, d("1")));
    let j = state_json(&e);
    assert!(j.contains("\"open_positions\":[{\"id\":1") && j.contains("\"merge_positions\":true,"), "{}", &j[j.len() - 80..]);
}

#[test]
fn split_a_position_into_parts_and_close_one_part() {
    let mut e = demo();
    let (a, b) = book();
    let mut r = req(OrderSide::Buy, OrderKind::Market, "1");
    r.tp_pct = Some(d("0.1"));
    e.place(&r, &a, &b, 1).unwrap(); // 1 @100, cost 100.9
    let id = e.positions()[0].id;
    let ids = e.split(id, 3, d("0.0001")).unwrap();
    assert_eq!(ids.len(), 3);
    let q: Vec<Decimal> = e.positions().iter().map(|p| p.qty).collect();
    assert_eq!(q, vec![d("0.3334"), d("0.3333"), d("0.3333")], "first part takes the rounding rest");
    assert!(e.positions().iter().all(|p| p.entry() == Some(d("100")) && p.tp == Some(d("110"))));
    let cost: Decimal = e.positions().iter().fold(Decimal::ZERO, |a, p| a.add(&p.cost).unwrap());
    assert_eq!(cost, d("100.9"), "cost is shared, nothing lost");
    // close one third
    e.close_position(ids[1], d("0.0001"), d("0.01"), &lv(&[("110", "5")]), 2, "close").unwrap();
    assert_eq!(e.positions().len(), 2);
    assert_eq!(e.balance("BTC"), d("0.6667"));
    assert_eq!(e.split(id, 1, d("0.0001")), Err(Reject::SizeTooSmall));
    assert_eq!(e.split(id, 20, d("1")), Err(Reject::SizeTooSmall), "parts smaller than the increment");
    assert_eq!(e.split(999, 2, d("0.0001")), Err(Reject::UnknownPosition));
}

#[test]
fn risk_limits_refuse_manual_orders_but_never_exits() {
    let mut e = Engine::default_demo(); // double-click guard on (700 ms)
    let (a, b) = book();
    e.risk.max_order_quote = Some(d("150"));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Market, "2"), &a, &b, 1_000), Err(Reject::RiskOrderSize), "2 × 100 > 150");
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 2_000).unwrap();
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 2_300), Err(Reject::RiskDuplicate), "same order 300 ms later");
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 3_000).unwrap();
    e.risk.max_positions = Some(2);
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Limit(d("90")), "1"), &a, &b, 4_000), Err(Reject::RiskPositions));
    // daily loss: close both at a loss of about 20 each, limit 30 → new buys refused today, exits still work
    e.risk.max_daily_loss = Some(d("30"));
    let ids: Vec<u64> = e.positions().iter().map(|p| p.id).collect();
    let low = lv(&[("80", "10")]);
    e.close_position(ids[0], d("0.00000001"), d("0.01"), &low, 5_000, "close").unwrap();
    assert!(!e.loss_blocked(5_000));
    e.close_position(ids[1], d("0.00000001"), d("0.01"), &low, 6_000, "close").unwrap();
    assert!(e.loss_blocked(6_000));
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Market, "0.1"), &a, &b, 7_000), Err(Reject::RiskDailyLoss));
    assert!(!e.loss_blocked(6_000 + 86_400_000), "a new day");
    // the log has the story
    let kinds: Vec<&str> = e.log().iter().map(|l| l.kind.as_str()).collect();
    assert!(kinds.contains(&"rejected") && kinds.contains(&"placed") && kinds.contains(&"close"), "{kinds:?}");
    let back = persist::load(&persist::save(&e)).unwrap();
    assert_eq!((back.risk.clone(), back.log().len()), (e.risk.clone(), e.log().len()));
}

#[test]
fn day_starts_at_local_midnight() {
    let mut e = demo();
    e.risk.day_offset_min = -300; // New York in winter
    // 2026-11-23 03:00 UTC = 22:00 New York on the 22nd → day started 2026-11-22 05:00 UTC
    assert_eq!(e.day_start(1_795_402_800_000), 1_795_323_600_000);
}

#[test]
fn journal_gets_every_event_once_and_closed_positions_with_pnl() {
    let mut e = demo();
    let (a, b) = book();
    e.risk.day_offset_min = -300; // Miami, winter
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 1_795_408_311_085).unwrap();
    let first = e.take_journal();
    let kinds: Vec<&str> = first.events.iter().map(|l| l.kind.as_str()).collect();
    assert_eq!(kinds, ["pos_opened", "placed"]);
    assert!(first.closed.is_empty());
    assert!(e.take_journal().events.is_empty(), "nothing twice");
    let pid = e.positions()[0].id;
    e.close_position(pid, d("0.00000001"), d("0.01"), &b, 1_795_408_371_085, "close").unwrap();
    let j = e.take_journal();
    assert_eq!(j.events.iter().map(|l| l.kind.as_str()).collect::<Vec<_>>(), ["pos_closed", "close"]);
    assert_eq!(j.closed.len(), 1);
    let row = journal::closed_row(&j.closed[0], e.risk.day_offset_min);
    assert!(row.starts_with(&format!("{pid},BTC-USD,1,100,99,")), "{row}");
    assert!(row.contains(",2026-11-22 23:31:51,2026-11-22 23:32:51,60,close,manual,"), "{row}");
    let days = journal::event_rows(&j.events, e.risk.day_offset_min);
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].0, "2026-11-22");
    assert!(journal::open_csv(&e).trim_end() == journal::OPEN_HEADER);
    // counters survive a restart; an old file without them journals its kept history once
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 1_795_408_400_000).unwrap();
    let mut back = persist::load(&persist::save(&e)).unwrap();
    assert_eq!(back.take_journal().events.len(), 2);
    let mut again = persist::load(&persist::save(&back)).unwrap();
    assert!(again.take_journal().events.is_empty());
    let old: String = persist::save(&e).lines().filter(|l| !l.starts_with("journal\t")).map(|l| format!("{l}\n")).collect();
    assert_eq!(persist::load(&old).unwrap().take_journal().events.len(), e.log().len());
    assert_eq!(journal::csv("a,\"b\""), "\"a,\"\"b\"\"\"");
}

#[test]
fn actions_without_a_time_argument_are_logged_at_the_wall_clock() {
    let mut e = demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 1_000).unwrap();
    let pid = e.positions()[0].id;
    e.set_clock(61_000);
    e.set_tp_sl(pid, Some(Some(d("110"))), None).unwrap();
    assert_eq!((e.log().last().unwrap().kind.as_str(), e.log().last().unwrap().ts), ("tpsl", 61_000));
    e.set_clock(5_000); // the clock never goes back
    e.split(pid, 2, d("0.00000001")).unwrap();
    assert_eq!(e.log().last().unwrap().ts, 61_000);
}

#[test]
fn positions_remember_who_opened_them_and_merging_with_manual_makes_them_manual() {
    let mut e = demo();
    let (a, b) = book();
    e.place(&req(OrderSide::Buy, OrderKind::Market, "1"), &a, &b, 1_000).unwrap();
    let mut s = req(OrderSide::Buy, OrderKind::Market, "1");
    s.reason = "strategy:mtf".into();
    e.place(&s, &a, &b, 2_000).unwrap();
    let src: Vec<&str> = e.positions().iter().map(|p| p.source.as_str()).collect();
    assert_eq!(src, ["manual", "strategy:mtf"]);
    // with "merge buys" on, a strategy buy never lands in the manual position
    e.merge_positions = true;
    e.place(&s, &a, &b, 3_000).unwrap();
    assert_eq!(e.positions().len(), 2);
    assert_eq!(e.positions()[1].qty, d("2"));
    // saved and loaded with the source; old files (no source column) load as manual
    let back = persist::load(&persist::save(&e)).unwrap();
    assert_eq!(back.positions()[1].source, "strategy:mtf");
    let old: String = persist::save(&e).lines().map(|l| if l.starts_with("pos\t") { l.rsplit_once('\t').unwrap().0.to_string() } else { l.to_string() }).map(|l| l + "\n").collect();
    assert!(persist::load(&old).unwrap().positions().iter().all(|p| p.source == "manual"));
    // merging a strategy position with a manual one → manual (the strategy no longer manages it)
    let ids: Vec<u64> = e.positions().iter().map(|p| p.id).collect();
    let kept = e.merge(&ids).unwrap();
    assert_eq!(e.positions().iter().find(|p| p.id == kept).unwrap().source, "manual");
    assert!(execution_engine::state_json_at(&e, 4_000).contains("\"source\":\"manual\""));
    // a closed strategy position keeps its source in history and the journal
    let mut e2 = demo();
    e2.place(&s, &a, &b, 1_000).unwrap();
    let pid = e2.positions()[0].id;
    e2.close_position(pid, d("0.00000001"), d("0.01"), &b, 2_000, "exit").unwrap();
    let j = e2.take_journal();
    assert_eq!(j.closed[0].source, "strategy:mtf");
    assert!(journal::closed_row(&j.closed[0], 0).contains(",exit,strategy:mtf,"));
}

fn cloud_req(price: &str, trigger: &str, reason: &str) -> cloud::CloudRequest {
    cloud::CloudRequest { product: "BTC-USD".into(), side: OrderSide::Buy, price: d(price), trigger: d(trigger), size: d("0.1"), base_increment: d("0.00000001"), quote_increment: d("0.01"),
        tp_pct: None, sl_pct: None, reason: reason.into(), expires_ms: None }
}

#[test]
fn cloud_order_goes_to_the_book_at_the_trigger_and_back_to_the_cloud_when_the_price_leaves() {
    let mut e = demo();
    let (a, b) = (lv(&[("95.00", "1")]), lv(&[("94.00", "1")]));
    // target 90, trigger 92 (2 above): price 95 → nothing
    let id = e.add_cloud(&cloud_req("90", "92", "strategy:s1"), 1).unwrap();
    assert!(!e.check_clouds("BTC-USD", d("95"), &a, &b, 1_000));
    assert!(e.open_orders().is_empty());
    // price 92 → a limit buy at 90 rests in the book, owned by the strategy
    assert!(e.check_clouds("BTC-USD", d("92"), &a, &b, 2_000));
    let c = e.clouds().iter().find(|c| c.id == id).unwrap().clone();
    let oid = c.live.unwrap();
    let o = e.open_orders().iter().find(|o| o.id == oid).unwrap();
    assert_eq!((o.kind, o.reason.as_str()), (OrderKind::Limit(d("90")), "strategy:s1"));
    // back price = 92 + 2 = 94: at 93.9 it stays, at 94 it returns to the cloud
    assert_eq!(c.back_price(), d("94"));
    e.check_clouds("BTC-USD", d("93.9"), &a, &b, 3_000);
    assert_eq!(e.open_orders().len(), 1);
    assert!(e.check_clouds("BTC-USD", d("94"), &a, &b, 4_000));
    assert!(e.open_orders().is_empty());
    assert_eq!(e.clouds()[0].live, None);
    // down again after the retry pause → back in the book; a trade through 90 fills it → the cloud order is done
    assert!(!e.check_clouds("BTC-USD", d("92"), &a, &b, 10_000), "retry waits 30 s");
    assert!(e.check_clouds("BTC-USD", d("92"), &a, &b, 40_000));
    assert_eq!(e.open_orders().len(), 1);
    e.on_trade("BTC-USD", d("89"), d("1"), 41_000);
    assert!(e.check_clouds("BTC-USD", d("89"), &a, &b, 42_000));
    assert!(e.clouds().is_empty());
    assert_eq!(e.positions().len(), 1);
    assert_eq!(e.positions()[0].source, "strategy:s1");
}

#[test]
fn cloud_orders_need_a_trigger_on_the_market_side_expire_and_survive_a_restart() {
    let mut e = demo();
    assert_eq!(e.add_cloud(&cloud_req("90", "89", ""), 1), Err(Reject::BadTrigger));
    let mut r = cloud_req("90", "92", "");
    r.expires_ms = Some(5_000);
    e.add_cloud(&r, 1).unwrap();
    e.add_cloud(&cloud_req("80", "81.6", ""), 1).unwrap();
    assert_eq!(cloud::trigger_for(OrderSide::Buy, d("80"), d("2")), Some(d("81.6")));
    let back = persist::load(&persist::save(&e)).unwrap();
    assert_eq!(back.clouds(), e.clouds());
    let (a, b) = (lv(&[("95.00", "1")]), lv(&[("94.00", "1")]));
    assert!(e.check_clouds("BTC-USD", d("95"), &a, &b, 6_000));
    assert_eq!(e.clouds().len(), 1, "the first one expired");
    assert_eq!(e.cancel_clouds(None, Some("manual")), 1);
}

#[test]
fn resting_orders_stop_at_the_venue_limit_per_pair() {
    let mut e = demo();
    e.venue_max_open = 3;
    let (a, b) = book();
    for i in 0..3 { e.place(&req(OrderSide::Buy, OrderKind::Limit(d(&format!("9{i}"))), "0.01"), &a, &b, i).unwrap(); }
    assert_eq!(e.place(&req(OrderSide::Buy, OrderKind::Limit(d("80")), "0.01"), &a, &b, 9), Err(Reject::VenueOrderLimit));
    // a market order does not rest, so it is allowed
    assert!(e.place(&req(OrderSide::Buy, OrderKind::Market, "0.01"), &a, &b, 10).is_ok());
}

#[test]
fn day_results_per_source_with_losing_streak() {
    let mut e = demo();
    let (a, b) = book();
    let buy = |e: &mut Engine, src: &str, t: i64| { let mut r = req(OrderSide::Buy, OrderKind::Market, "0.1"); r.reason = src.into(); e.place(&r, &a, &b, t).unwrap(); };
    // three strategy trades, each closed at a loss (bought at 100, sold at 99 minus fees)
    for t in 0..3 { buy(&mut e, "strategy:s1", 1_000 + t); let id = e.positions().last().unwrap().id; e.close_position(id, d("0.00000001"), d("0.01"), &b, 2_000 + t, "strategy:s1 sl").unwrap(); }
    let days = e.day_results(10_000);
    let (r, n) = days["strategy:s1"];
    assert!(r < Decimal::ZERO);
    assert_eq!(n, 3);
    assert!(!days.contains_key("manual"));
}

#[test]
fn grid_orders_are_tagged_and_still_risk_checked() {
    let mut e = Engine::default_demo();
    e.risk.dup_ms = 0;
    let (a, b) = book();
    e.risk.max_order_quote = Some(d("150"));
    let mut big = req(OrderSide::Buy, OrderKind::Market, "2");
    big.reason = "grid:1:abc".into();
    assert_eq!(e.place(&big, &a, &b, 1_000), Err(Reject::RiskOrderSize), "a grid order is a manual order: limits apply");
    let mut one = req(OrderSide::Buy, OrderKind::Market, "1");
    one.reason = "grid:1:abc".into();
    e.place(&one, &a, &b, 2_000).unwrap();
    assert_eq!(e.positions().last().unwrap().source, "grid:1:abc");
    assert_eq!(source_of("grid:2:x"), "grid:2:x");
    assert_eq!(source_of("tp"), "manual");
}

#[test]
fn a_resting_orders_tp_and_sl_can_be_changed_before_it_fills() {
    let mut e = demo();
    let (a, b) = book();
    let mut r = req(OrderSide::Buy, OrderKind::Limit(d("90")), "1");
    r.tp_pct = Some(d("0.05")); r.sl_pct = Some(d("0.02"));
    let id = e.place(&r, &a, &b, 1).unwrap();
    e.set_order_tp_sl(id, Some(Some(d("0.03"))), Some(None)).unwrap();
    let o = e.open_orders().iter().find(|o| o.id == id).unwrap();
    assert_eq!((o.tp_pct, o.sl_pct), (Some(d("0.03")), None));
    assert_eq!(e.set_order_tp_sl(id, None, Some(Some(d("0")))), Err(Reject::BadPrice));
    assert_eq!(e.set_order_tp_sl(999, None, None), Err(Reject::UnknownOrder));
}

#[test]
fn take_profit_fills_at_its_price_as_maker_even_through_a_wide_spread() {
    // owner 2026-12-03: TP closed at market paid the taker fee and, with bids far below, sold under the entry
    let mut e = demo();
    let (a, b) = book();
    let mut r = req(OrderSide::Buy, OrderKind::Market, "1");
    r.tp_pct = Some(d("0.03"));
    e.place(&r, &a, &b, 1).unwrap();
    let p = e.positions()[0].clone();
    let entry = p.entry().unwrap();
    let tp = p.tp.unwrap();
    let inc = (d("0.00000001"), d("0.01"));
    // a trade exactly at the TP leaves it in the queue; one above it fills it
    assert_eq!(e.check_triggers("BTC-USD", tp, inc.0, inc.1, &lv(&[("90", "5")]), 2), 0);
    assert_eq!(e.check_triggers("BTC-USD", d("200"), inc.0, inc.1, &lv(&[("90", "5")]), 3), 1);
    assert!(e.positions().is_empty());
    let c = e.closed_positions().last().unwrap().clone();
    assert_eq!((c.reason.as_str(), c.exit), ("tp", tp));
    assert!(c.realized > d("0"), "TP above the entry {entry} must not lose");
    let f = e.fills().last().unwrap();
    assert_eq!((f.price, f.liquidity), (tp, Liquidity::Maker));
}

#[test]
fn a_position_closed_in_several_fills_is_reported_whole_with_its_average_exit() {
    // owner 2026-12-02: the record of a stop that walked the book showed only its last piece («1 coin for $0.35»)
    let mut e = demo();
    let (a, b) = book();
    let mut r = req(OrderSide::Buy, OrderKind::Market, "3");
    r.sl_pct = Some(d("0.01"));
    e.place(&r, &a, &b, 1).unwrap();
    let inc = (d("0.00000001"), d("0.01"));
    let bids = lv(&[("99", "1"), ("98", "1"), ("97", "5")]);
    assert_eq!(e.check_triggers("BTC-USD", d("98"), inc.0, inc.1, &bids, 2), 1);
    let c = e.closed_positions().last().unwrap().clone();
    assert_eq!((c.qty, c.exit, c.reason.as_str()), (d("3"), d("98"), "sl"));
}
