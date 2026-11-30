use strategy_core::review::*;

fn item(order: bool, sl: Option<f64>) -> Item {
    Item { order, id: 7, product: "X-USD".into(), strategy: "ai-zone-01".into(), short: false, entry: 100.0, qty: 0.1, tp: Some(104.0), sl, first_sl: sl, mark: 101.0, age_s: 60 }
}
fn dec(action: Action, chance: Option<f64>) -> Decision { Decision { key: "o7".into(), action, chance, why: String::new() } }

#[test]
fn the_answer_is_read_from_the_first_json_array() {
    let t = "Вот анализ:\n[{\"key\":\"o7\",\"action\":\"cancel\",\"chance\":35,\"why\":\"продавцы давят\"},{\"key\":\"p3\",\"action\":\"MOVE\",\"tp\":105.5,\"sl\":null},{\"key\":\"p4\",\"action\":\"sell\"},{\"action\":\"keep\"}]\nвсё";
    let d = parse(t);
    assert_eq!(d.len(), 2, "unknown actions and entries without a key are skipped");
    assert_eq!(d[0], Decision { key: "o7".into(), action: Action::Cancel, chance: Some(35.0), why: "продавцы давят".into() });
    assert_eq!(d[1].action, Action::Move { tp: Some(105.5), sl: None });
    assert!(parse("no json here").is_empty());
    assert!(parse("[broken").is_empty());
}

#[test]
fn the_owners_rules_are_checked_whatever_the_ai_says() {
    let o = item(true, Some(98.0));
    // cancel: only orders, only below 50 %
    assert_eq!(refuse(&o, &dec(Action::Cancel, Some(40.0))), None);
    assert_eq!(refuse(&o, &dec(Action::Cancel, Some(55.0))), Some("chance_not_low"));
    assert_eq!(refuse(&o, &dec(Action::Cancel, None)), Some("chance_not_low"));
    assert_eq!(refuse(&item(false, Some(98.0)), &dec(Action::Cancel, Some(10.0))), Some("cancel_position"));
    // a stop closer to the entry: fine; further: the risk would grow
    assert_eq!(refuse(&o, &dec(Action::Move { tp: None, sl: Some(99.0) }, None)), None);
    assert_eq!(refuse(&o, &dec(Action::Move { tp: None, sl: Some(97.0) }, None)), Some("risk_grows"));
    // the first stop counts, not the current one (no creeping away step by step)
    let moved = Item { sl: Some(99.0), first_sl: Some(98.0), ..o.clone() };
    assert_eq!(refuse(&moved, &dec(Action::Move { tp: None, sl: Some(98.5) }, None)), None);
    assert_eq!(refuse(&moved, &dec(Action::Move { tp: None, sl: Some(97.9) }, None)), Some("risk_grows"));
    // sides: a long's stop below the price, its target above
    assert_eq!(refuse(&o, &dec(Action::Move { tp: None, sl: Some(100.5) }, None)), Some("sl_wrong_side"));
    assert_eq!(refuse(&o, &dec(Action::Move { tp: Some(99.0), sl: None }, None)), Some("tp_wrong_side"));
    assert_eq!(refuse(&o, &dec(Action::Move { tp: Some(106.0), sl: None }, None)), None);
    // a position is judged against its current price
    let p = item(false, Some(98.0));
    assert_eq!(refuse(&p, &dec(Action::Move { tp: None, sl: Some(100.5) }, None)), None, "breakeven stop under the price 101");
    assert_eq!(refuse(&p, &dec(Action::Move { tp: Some(100.8), sl: None }, None)), Some("tp_wrong_side"));
    // no stop before: any stop on the right side lowers the risk
    assert_eq!(refuse(&item(true, None), &dec(Action::Move { tp: None, sl: Some(90.0) }, None)), None);
    // a short is mirrored
    let s = Item { short: true, sl: Some(102.0), first_sl: Some(102.0), tp: Some(96.0), ..o.clone() };
    assert_eq!(refuse(&s, &dec(Action::Move { tp: None, sl: Some(101.0) }, None)), None);
    assert_eq!(refuse(&s, &dec(Action::Move { tp: None, sl: Some(103.0) }, None)), Some("risk_grows"));
    assert_eq!(refuse(&s, &dec(Action::Move { tp: Some(101.0), sl: None }, None)), Some("tp_wrong_side"));
    assert_eq!(refuse(&o, &dec(Action::Move { tp: None, sl: None }, None)), Some("nothing_to_move"));
}

#[test]
fn the_request_carries_every_item_and_its_market() {
    let u = user_prompt(&[item(true, Some(98.0)), item(false, None)], &[("X-USD".into(), vec![("zsup", 0.42), ("bsh5m", 61.0)])], "2026-11-28T22:00:00Z");
    assert!(u.contains("\"key\":\"o7\"") && u.contains("\"key\":\"p7\""));
    assert!(u.contains("\"first_sl\":98") && u.contains("\"first_sl\":null"));
    assert!(u.contains("\"pnl_pct\":1") && u.contains("\"pnl_pct\":null"));
    assert!(u.contains("\"X-USD\":{\"zsup\":0.42,\"bsh5m\":61}"));
    assert!(system_prompt("ru-RU").contains("in Russian"));
}
