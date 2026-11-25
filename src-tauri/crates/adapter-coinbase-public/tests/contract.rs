use adapter_coinbase_public::json::{parse, Json};
use adapter_coinbase_public::time::parse_rfc3339;
use adapter_coinbase_public::*;
use domain_types::*;
use market_ingestion::*;

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }

#[test]
fn json_parser_strictness_and_precision() {
    let j = parse(r#" {"a":[1,-2.50,3e2,true,null],"s":"q\"\\\n\u00e9\ud83d\ude80","n":{}} "#).unwrap();
    assert_eq!(j.get("a").unwrap().arr().unwrap()[1], Json::Num("-2.50".into()), "numbers kept as text");
    assert_eq!(j.get("s").unwrap().str(), Some("q\"\\\né🚀"));
    for bad in ["", "{", "[1,]", "{\"a\":1,}", "01", "1.", "\"\\x\"", "\"\u{1}\"", "[1] x", "\"\\ud83d\"", "tru"] {
        assert!(parse(bad).is_err(), "should reject {bad:?}");
    }
    let deep = "[".repeat(100) + &"]".repeat(100);
    assert!(parse(&deep).is_err(), "nesting limit");
}

#[test]
fn rfc3339_to_nanos() {
    // expected values computed independently with Python datetime
    assert_eq!(parse_rfc3339("2026-11-22T20:00:00.349812345Z"), Some(1_795_377_600_349_812_345));
    assert_eq!(parse_rfc3339("2023-02-09T20:32:50.714964855Z"), Some(1_675_974_770_714_964_855));
    assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_rfc3339("1999-12-31T23:59:59Z"), Some(946_684_799_000_000_000));
    assert_eq!(parse_rfc3339("2024-02-29T12:00:00Z"), Some(1_709_208_000_000_000_000));
    assert_eq!(parse_rfc3339("2024-02-29T14:00:00+02:00"), Some(1_709_208_000_000_000_000));
    assert_eq!(parse_rfc3339("2026-11-22T19:59:59.9Z"), Some(1_795_377_599_900_000_000));
    for bad in ["2026-13-01T00:00:00Z", "2026-11-22 20:00:00", "2026-11-22T20:00:00.Z", "garbage", "2026-11-22T20:00:00+0200"] {
        assert_eq!(parse_rfc3339(bad), None, "{bad}");
    }
}

#[test]
fn subscribe_messages_match_docs_shape() {
    assert_eq!(subscribe_message(Channel::Level2, &["BTC-USD"], true), r#"{"type":"subscribe","product_ids":["BTC-USD"],"channel":"level2"}"#);
    assert_eq!(subscribe_message(Channel::MarketTrades, &["BTC-USD", "ETH-USD"], false), r#"{"type":"unsubscribe","product_ids":["BTC-USD","ETH-USD"],"channel":"market_trades"}"#);
    assert_eq!(subscribe_message(Channel::Heartbeats, &[], true), r#"{"type":"subscribe","product_ids":[],"channel":"heartbeats"}"#);
}

#[test]
fn venue_error_frames_keep_provider_message() {
    let e = parse_message(r#"{"type":"error","message":"failure to subscribe"}"#).unwrap_err();
    assert_eq!(e.provider_message.as_deref(), Some("failure to subscribe"));
    let e = parse_message(r#"{"channel":"l2_data","events":[{"type":"update","product_id":"BTC-USD","updates":[{"side":"bid","price_level":"1e3","new_quantity":"1"}]}]}"#).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidRequest);
    assert!(e.provider_message.unwrap().contains("price_level"), "exponent prices are rejected, not guessed");
}

fn fixture() -> Vec<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/coinbase/ws/session_btc_usd.jsonl");
    std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(String::from).collect()
}

/// End-to-end on the fixture: adapter parsing → sequence check → book and candles (ingestion).
#[test]
fn fixture_session_builds_book_detects_gap_and_resyncs() {
    let mut seq = SeqTracker::default();
    let mut book = OrderBook::new();
    let mut candles = CandleAggregator::new(InstrumentKey::spot("coinbase", "BTC-USD").unwrap(), 60_000_000_000);
    let mut heartbeats = 0;
    let mut gaps = vec![];
    let mut states = vec![];

    for (i, line) in fixture().iter().enumerate() {
        let m = parse_message(line).unwrap_or_else(|e| panic!("line {i}: {e:?}"));
        if i == 7 { seq.reset(); } // fixture line 8 simulates a reconnect: numbering restarts
        if let Some(s) = m.sequence_num {
            if let SeqCheck::Gap { missed } = seq.observe(s) {
                gaps.push((s, missed));
                book.mark_out_of_sync("sequence gap");
            }
        }
        for ev in m.events {
            match ev {
                Event::Book(b) => book.apply(&b),
                Event::Trades { trades, .. } => for t in &trades { candles.push(t) },
                Event::Heartbeat { counter } => { heartbeats += 1; assert_eq!(counter, 3049); }
                _ => {}
            }
        }
        states.push(book.integrity());
        if i == 2 {
            let v = book.view(20, None);
            assert_eq!(v.bids[0], Level { price: d("97000.00"), size: d("0.75000000"), cumulative: d("0.75000000") });
            assert_eq!(v.asks[0].price, d("97000.50"));
            assert_eq!(v.spread, Some(d("0.50")));
            assert_eq!(book.last_event, Some(1_795_377_600_349_812_345), "engine time from event_time");
        }
    }
    assert_eq!(gaps, vec![(7, 1)]);
    assert_eq!(states[6], Integrity::OutOfSync("sequence gap"));
    assert_eq!(states[7], Integrity::Synced, "fresh snapshot after reconnect restores the book");
    assert_eq!(book.view(20, None).bids[0].price, d("96998.00"));
    assert_eq!(heartbeats, 1);

    // trades: 19:59 bar (1 trade), 20:00 bar (2 trades; the re-sent 700000002 is a duplicate), 20:01 open bar
    let done = candles.completed();
    assert_eq!(done.len(), 2);
    assert_eq!((done[1].open, done[1].close, done[1].trades, done[1].volume), (d("97000.01"), d("97001.00"), 2, d("0.07000000")));
    assert_eq!(candles.current().unwrap().trades, 1);
    assert_eq!(candles.stats.duplicates, 1);
}

#[test]
fn reported_side_is_not_interpreted() {
    let line = &fixture()[3];
    let m = parse_message(line).unwrap();
    let Event::Trades { snapshot, trades } = &m.events[0] else { panic!() };
    assert!(*snapshot);
    assert_eq!(trades[0].reported_side, Some(Side::Ask));
    assert_eq!(trades[0].ts_exchange, 1_795_377_599_900_000_000);
}

#[test]
fn manifest_channels_match_what_the_parser_handles() {
    use venue_registry::{manifests::coinbase, DataChannel};
    let spot = &coinbase().markets[0];
    for ch in [DataChannel::Level2, DataChannel::Trades, DataChannel::Heartbeats] {
        assert!(spot.public_data.contains(&ch), "{ch:?} declared public in manifest");
    }
}

#[test]
fn rest_candles_url_and_parse() {
    use adapter_coinbase_public::rest::*;
    assert_eq!(candles_url("BTC-USD", Granularity::OneMinute, 1_800_000_000, 300),
        "https://api.coinbase.com/api/v3/brokerage/market/products/BTC-USD/candles?start=1799982000&end=1800000000&granularity=ONE_MINUTE&limit=300");
    assert!(candles_url("BTC-USD", Granularity::OneMinute, 0, 9999).ends_with("limit=350"), "venue max");
    // newest first, as the venue returns it; numbers as strings
    let body = r#"{"candles":[
        {"start":"1800000060","low":"96990.00","high":"97010.00","open":"97000.00","close":"97005.00","volume":"1.5"},
        {"start":"1800000000","low":"96900.00","high":"97001.00","open":"96950.00","close":"97000.00","volume":"12.25"}]}"#;
    let now = 1_800_000_090 * 1_000_000_000;
    let c = parse_candles("BTC-USD", Granularity::OneMinute, body, now).unwrap();
    assert_eq!(c.len(), 2);
    assert_eq!(c[0].start, 1_800_000_000 * 1_000_000_000, "sorted oldest first");
    assert!(c[0].complete && !c[1].complete, "the bucket still open at 'now' is incomplete");
    assert_eq!(c[0].volume, d("12.25"));
    let e = parse_candles("BTC-USD", Granularity::OneMinute, r#"{"error":"NOT_FOUND","message":"product not found"}"#, now).unwrap_err();
    assert_eq!((e.provider_code.as_deref(), e.provider_message.as_deref()), (Some("NOT_FOUND"), Some("product not found")));
}

#[test]
fn market_session_merges_history_live_trades_and_health() {
    use adapter_coinbase_public::rest::*;
    let key = InstrumentKey::spot("coinbase", "BTC-USD").unwrap();
    let mut s = MarketSession::new(key, 60_000_000_000);
    // history: 19:58 and 19:59 complete (fixture session starts 20:00)
    let hist = r#"{"candles":[{"start":"1795377480","low":"96900","high":"96990","open":"96950","close":"96980","volume":"3"},{"start":"1795377540","low":"96970","high":"97000","open":"96980","close":"96995","volume":"2"}]}"#;
    s.load_history(parse_candles("BTC-USD", Granularity::OneMinute, hist, 1_795_377_600_000_000_000).unwrap());
    let mut now_ms = 1_795_377_600_000;
    for line in fixture() {
        let m = parse_message(&line).unwrap();
        now_ms += 50;
        if m.channel == "l2_data" && m.sequence_num == Some(0) { s.on_reconnect(); }
        if let Some(q) = m.sequence_num { s.on_sequence(q); }
        for ev in m.events {
            match ev {
                Event::Book(b) => s.on_book(&b, now_ms),
                Event::Trades { trades, .. } => s.on_trades(&trades, now_ms),
                _ => {}
            }
        }
    }
    let snap = s.snapshot(20, now_ms, 5_000, 500);
    assert_eq!(snap.gaps, 1);
    assert_eq!(snap.reconnects, 1);
    assert_eq!(snap.book.integrity, Integrity::Synced);
    // 19:58 hist, 19:59 hist merged with the fixture's 19:59:59.9 trade, 20:00 local, 20:01 local open
    let starts: Vec<i128> = snap.candles.iter().map(|c| c.start / 1_000_000_000).collect();
    assert_eq!(starts, vec![1_795_377_480, 1_795_377_540, 1_795_377_600, 1_795_377_660]);
    assert_eq!(snap.candles[1].open, d("96980"), "open stays from history");
    assert_eq!(snap.candles[1].close, d("96995.00"), "close from the live trade");
    assert_eq!(snap.candles[1].volume, d("2.01000000"));
    assert!(!snap.candles[3].complete);
    assert_eq!(snap.trades.len(), 4, "duplicate trade shown once");
    assert_eq!(snap.trades[0].trade_id, "700000004", "newest first");
    assert!(matches!(snap.freshness, Freshness::Fresh { .. }));
    assert_eq!(s.snapshot(20, now_ms + 6_000, 5_000, 2).candles.len(), 2, "max candles respected");
    assert!(matches!(s.snapshot(20, now_ms + 6_000, 5_000, 2).freshness, Freshness::Stale { .. }));
}

#[test]
fn snapshot_wire_json_is_valid_and_exact() {
    let key = InstrumentKey::spot("coinbase", "BTC-USD").unwrap();
    let mut s = MarketSession::new(key, 60_000_000_000);
    for line in fixture().iter().take(5) {
        let m = parse_message(line).unwrap();
        for ev in m.events {
            match ev { Event::Book(b) => s.on_book(&b, 1_795_377_600_500), Event::Trades { trades, .. } => s.on_trades(&trades, 1_795_377_630_100), _ => {} }
        }
    }
    let snap = s.snapshot(20, 1_795_377_630_200, 5_000, 500);
    let full = market_ingestion::wire::snapshot_json("coinbase:spot:BTC-USD", "coinbase/ws", &snap, None);
    let j = parse(&full).expect("valid JSON");
    assert_eq!(j.get("v").unwrap().text(), Some("1"));
    assert_eq!(j.get("integrity").unwrap().str(), Some("synced"));
    let bids = j.get("book").unwrap().get("bids").unwrap().arr().unwrap();
    assert_eq!(bids[0], Json::Arr(vec![Json::Str("97000.00".into()), Json::Str("0.75000000".into()), Json::Str("0.75000000".into())]), "decimals exact, as strings");
    assert_eq!(j.get("candles_full"), Some(&Json::Bool(true)));
    let tail = market_ingestion::wire::snapshot_json("coinbase:spot:BTC-USD", "coinbase/ws", &snap, Some(1));
    let t = parse(&tail).unwrap();
    assert_eq!(t.get("candles").unwrap().arr().unwrap().len(), 1);
    assert_eq!(market_ingestion::wire::esc("a\"b\\c\n\u{1}"), "\"a\\\"b\\\\c\\n\\u0001\"");
    assert!(parse(&market_ingestion::wire::esc("тест \u{7f} 🚀")).is_ok());
}

#[test]
fn public_products_parse_sort_and_wire() {
    use adapter_coinbase_public::rest::*;
    assert_eq!(products_url("SPOT"), "https://api.coinbase.com/api/v3/brokerage/market/products?product_type=SPOT");
    let body = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/coinbase/rest/products_spot.json")).unwrap();
    let ps = parse_products(&body).unwrap();
    // BTC notional 12000*60719.88 > ETH 95000.5*3012.5; invalid id skipped
    assert_eq!(ps.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["BTC-USD", "ETH-USD", "OLD-USD"]);
    assert_eq!(ps[0].change_24h_pct, Some(d("9.43")), "percent sign stripped");
    assert_eq!(ps[1].change_24h_pct, Some(d("-1.25")));
    assert_eq!(ps[0].quote_increment, Some(d("0.01")));
    assert!(ps[2].trading_disabled && ps[2].price.is_none());
    let j = parse(&products_json(&ps)).unwrap();
    let first = &j.arr().unwrap()[0];
    assert_eq!(first.get("name").unwrap().str(), Some("Bitcoin"));
    assert_eq!(first.get("price").unwrap().str(), Some("60719.88"));
    assert_eq!(j.arr().unwrap()[2].get("price"), Some(&Json::Null));
}

#[test]
fn session_snapshot_groups_book_by_step() {
    let mut s = MarketSession::new(InstrumentKey::spot("coinbase", "BTC-USD").unwrap(), 60_000_000_000);
    for line in fixture().iter().take(3) {
        for ev in parse_message(line).unwrap().events { if let Event::Book(b) = ev { s.on_book(&b, 1); } }
    }
    let raw = s.snapshot(20, 2, 5_000, 10);
    let grouped = s.snapshot_with_step(20, Some(d("10")), 2, 5_000, 10);
    assert_eq!(raw.book.bids.len(), 3);
    // bids 97000.00, 96999.99, 96990.00 → 97000, 96990 (rounded down by 10)
    assert_eq!(grouped.book.bids.iter().map(|l| l.price.to_string()).collect::<Vec<_>>(), ["97000.00", "96990.00"]);
    assert_eq!(grouped.book.bids[1].size, d("4.25000000"));
    // asks 97000.50, 97010.00 → both 97010 (rounded up)
    assert_eq!(grouped.book.asks.len(), 1);
}

#[test]
fn chart_mode_wire_is_valid_for_every_mode() {
    use market_ingestion::wire::{snapshot_json_mode, ChartMode};
    let mut s = MarketSession::new(InstrumentKey::spot("coinbase", "BTC-USD").unwrap(), 60_000_000_000);
    for line in fixture() {
        for ev in parse_message(&line).unwrap().events {
            match ev { Event::Book(b) => s.on_book(&b, 1), Event::Trades { trades, .. } => s.on_trades(&trades, 1), _ => {} }
        }
    }
    let snap = s.snapshot(20, 2, 5_000, 500);
    for (mode, tail) in [(ChartMode::Candles, None), (ChartMode::Candles, Some(2)), (ChartMode::Ticks, None), (ChartMode::Ticks, Some(1)), (ChartMode::NTrades(2), None), (ChartMode::NTrades(2), Some(1)), (ChartMode::CandlesTf(300), None), (ChartMode::CandlesTf(3_600), Some(2))] {
        let txt = snapshot_json_mode("coinbase:spot:BTC-USD", "fixture", &s, &snap, mode, tail);
        let j = parse(&txt).unwrap_or_else(|e| panic!("{mode:?} {tail:?}: {e:?}\n{txt}"));
        assert_eq!(j.get("chart_mode").unwrap().str(), Some(mode.as_str().as_str()));
        assert_eq!(j.get("candles_full"), Some(&Json::Bool(tail.is_none())), "{mode:?}");
        match mode {
            ChartMode::Ticks => assert_eq!(j.get("ticks").unwrap().arr().unwrap().len(), if tail.is_some() { 1 } else { 4 }),
            ChartMode::NTrades(_) => {
                // 4 unique trades, N=2 → bars 0 and 1
                let rows = j.get("candles").unwrap().arr().unwrap();
                assert_eq!(rows.len(), if tail.is_some() { 1 } else { 2 });
                assert_eq!(j.get("bar_times").unwrap().arr().unwrap().len(), rows.len());
            }
            ChartMode::Candles | ChartMode::CandlesTf(_) => assert!(!j.get("candles").unwrap().arr().unwrap().is_empty(), "{mode:?}"),
        }
    }
    assert_eq!(ChartMode::parse("n_trades:100"), Some(ChartMode::NTrades(100)));
    assert_eq!(ChartMode::parse("n_trades:0"), None);
    assert_eq!(ChartMode::parse("x"), None);
    assert!(adapter_coinbase_public::rest::CHART_INTERVALS.iter().all(|i| adapter_coinbase_public::rest::granularity_for(*i).is_some()));
    assert_eq!(adapter_coinbase_public::rest::granularity_for(43_200).map(|(g, k)| (g.seconds(), k)), Some((21_600, 2)));
}

#[test]
fn rest_product_book_parses_and_sorts() {
    use adapter_coinbase_public::rest::{parse_product_book, product_book_url};
    let body = r#"{"pricebook":{"product_id":"ETH-USD","bids":[{"price":"2999.5","size":"1.2"},{"price":"3000.1","size":"0.5"}],"asks":[{"price":"3001","size":"2"},{"price":"3000.2","size":"0.1"}],"time":"2026-11-22T12:00:00Z"}}"#;
    let (bids, asks) = parse_product_book(body).unwrap();
    assert_eq!(bids[0].0, domain_types::Decimal::parse("3000.1").unwrap());
    assert_eq!(asks[0].0, domain_types::Decimal::parse("3000.2").unwrap());
    assert!(parse_product_book(r#"{"error":"NOT_FOUND","message":"no product"}"#).is_err());
    assert!(product_book_url("ETH-USD", 5000).ends_with("product_id=ETH-USD&limit=1000"));
}

#[test]
fn perpetual_futures_products_and_keys() {
    // shape per the Advanced Trade docs (List Public Products, product_type=FUTURE); values illustrative
    let body = r#"{"products":[
      {"product_id":"BIP-20DEC30-CDE","price":"60125","volume_24h":"25000","base_increment":"1","quote_increment":"5","product_type":"FUTURE","status":"","trading_disabled":false,
       "base_display_symbol":"","quote_display_symbol":"","display_name":"BTC PERP",
       "future_product_details":{"venue":"cde","contract_code":"BIP","contract_size":"0.01","contract_root_unit":"BTC","contract_expiry_type":"PERPETUAL","perpetual_details":{"funding_rate":"0.000012","open_interest":"1234.5"}}},
      {"product_id":"ETP-20DEC30-CDE","price":"2310.5","volume_24h":"90000","base_increment":"1","quote_increment":"0.5","product_type":"FUTURE",
       "future_product_details":{"contract_size":"0.1","contract_root_unit":"ETH","group_description":"nano Ether Perp"}}
    ],"num_products":2}"#;
    let ps = rest::parse_products(body).unwrap();
    assert_eq!(ps.len(), 2);
    // notional: 25000 × 60125 × 0.01 ≈ 15.0 M > 90000 × 2310.5 × 0.1 ≈ 20.8 M? ETH first
    assert_eq!(ps[0].id, "ETP-20DEC30-CDE");
    let b = ps.iter().find(|p| p.id == "BIP-20DEC30-CDE").unwrap();
    assert_eq!((b.base.as_str(), b.quote.as_str(), b.market.as_str(), b.base_name.as_str()), ("BTC", "USD", "futures", "BTC PERP"));
    assert_eq!(b.contract_size.unwrap().to_string(), "0.01");
    assert_eq!(b.funding_rate.unwrap().to_string(), "0.000012");
    assert_eq!(b.open_interest.unwrap().to_string(), "1234.5");
    assert_eq!(ps[0].base_name, "nano Ether Perp");
    let j = rest::products_json(&ps);
    assert!(j.contains(r#""market":"futures","contract_size":"0.01","funding_rate":"0.000012""#), "{j}");
    assert!(rest::futures_url().ends_with("market/products?product_type=FUTURE"));
    // keys: futures for -CDE ids, spot otherwise
    assert!(is_futures("BIP-20DEC30-CDE") && !is_futures("BTC-USD"));
    assert_eq!(instrument_key("BIP-20DEC30-CDE").unwrap().market(), domain_types::MarketType::Futures);
    assert_eq!(instrument_key("BTC-USD").unwrap().market(), domain_types::MarketType::Spot);
}

#[test]
fn rest_market_trades_url_and_parse() {
    use adapter_coinbase_public::rest::{market_trades_url, parse_market_trades};
    assert_eq!(market_trades_url("BTC-USD", 5000, 100, 200), "https://api.coinbase.com/api/v3/brokerage/market/products/BTC-USD/ticker?limit=1000&start=100&end=200");
    let body = r#"{"trades":[{"trade_id":"35","product_id":"BTC-USD","price":"91000.5","size":"0.01","time":"2026-11-24T05:00:01.250Z","side":"BUY","exchange":"coinbase"},
        {"trade_id":"34","product_id":"BTC-USD","price":"91000.1","size":"0.2","time":"2026-11-24T05:00:00.5Z","side":"SELL"},
        {"trade_id":"x","product_id":"BTC-USD","price":"bad","size":"1","time":"2026-11-24T05:00:00Z"}],"best_bid":"91000","best_ask":"91001"}"#;
    let t = parse_market_trades("BTC-USD", body).unwrap();
    assert_eq!(t.len(), 2);
    assert_eq!(t[0].trade_id, "35");
    assert!(t[0].ts_exchange > t[1].ts_exchange);
    assert!(parse_market_trades("BTC-USD", r#"{"error":"NOT_FOUND","message":"no product"}"#).is_err());
}

#[test]
fn price_increment_wins_when_coarser() {
    use adapter_coinbase_public::rest::parse_products;
    let body = r#"{"products":[{"product_id":"BIP-20DEC30-CDE","price":"60125","volume_24h":"1","base_increment":"1","quote_increment":"0.01","price_increment":"5","product_type":"FUTURE","status":"","trading_disabled":false},
      {"product_id":"BTC-USD","price":"60125","volume_24h":"1","base_increment":"0.00000001","quote_increment":"0.01","price_increment":"0.01","product_type":"SPOT","status":"online","trading_disabled":false}]}"#;
    let ps = parse_products(body).unwrap();
    let inc = |id: &str| ps.iter().find(|p| p.id == id).and_then(|p| p.quote_increment).map(|d| d.to_string());
    assert_eq!(inc("BIP-20DEC30-CDE").as_deref(), Some("5"));
    assert_eq!(inc("BTC-USD").as_deref(), Some("0.01"));
}

#[test]
fn futures_max_leverage_from_margin_rates() {
    use adapter_coinbase_public::rest::{parse_products, products_json};
    let body = r#"{"products":[
      {"product_id":"BIP-20DEC30-CDE","price":"60125","volume_24h":"1","base_increment":"1","quote_increment":"5","product_type":"FUTURE","future_product_details":{"contract_size":"0.01","contract_root_unit":"BTC","intraday_margin_rate":{"long_margin_rate":"0.1","short_margin_rate":"0.1"}}},
      {"product_id":"SLP-20DEC30-CDE","price":"150","volume_24h":"1","base_increment":"1","quote_increment":"0.01","product_type":"FUTURE","future_product_details":{"contract_size":"5","contract_root_unit":"SOL","intraday_margin_rate":{"long_margin_rate":"0.19","short_margin_rate":"0.2"}}},
      {"product_id":"ETP-20DEC30-CDE","price":"3000","volume_24h":"1","base_increment":"1","quote_increment":"0.5","product_type":"FUTURE","future_product_details":{"contract_size":"0.1","perpetual_details":{"max_leverage":"10"}}},
      {"product_id":"XPP-20DEC30-CDE","price":"2","volume_24h":"1","base_increment":"1","quote_increment":"0.0001","product_type":"FUTURE","future_product_details":{"contract_size":"500"}}]}"#;
    let ps = parse_products(body).unwrap();
    let lev = |id: &str| ps.iter().find(|p| p.id == id).unwrap().max_leverage;
    assert_eq!((lev("BIP-20DEC30-CDE"), lev("SLP-20DEC30-CDE"), lev("ETP-20DEC30-CDE"), lev("XPP-20DEC30-CDE")), (Some(10), Some(5), Some(10), None));
    assert!(products_json(&ps).contains("\"max_lev\":10"));
}
