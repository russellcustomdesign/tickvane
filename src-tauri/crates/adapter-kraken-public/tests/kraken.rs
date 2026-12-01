use adapter_coinbase_public::rest::Granularity;
use adapter_coinbase_public::{Channel, Event};
use adapter_kraken_public as kr;
use domain_types::{BookEventKind, Decimal, Side};

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }

#[test]
fn ids_and_symbols() {
    assert_eq!(kr::id_of("BTC/USD"), "BTC-USD");
    assert_eq!(kr::symbol_of("BTC-USD"), "BTC/USD");
    assert_eq!(kr::v2_symbol("XBT/USD"), "BTC/USD");
    assert_eq!(kr::v2_symbol("XDG/USD"), "DOGE/USD");
    assert_eq!(kr::v2_symbol("ETH/USDC"), "ETH/USDC");
}

#[test]
fn subscriptions() {
    let b = kr::subscribe(Channel::Level2, &["BTC-USD"], true).unwrap();
    assert!(b.contains("\"method\":\"subscribe\"") && b.contains("\"channel\":\"book\"") && b.contains("\"depth\":100") && b.contains("[\"BTC/USD\"]"));
    let t = kr::subscribe(Channel::MarketTrades, &["BTC-USD", "ETH-USD"], false).unwrap();
    assert!(t.contains("\"method\":\"unsubscribe\"") && t.contains("\"channel\":\"trade\"") && t.contains("\"ETH/USD\""));
    assert!(kr::subscribe(Channel::Heartbeats, &["BTC-USD"], true).is_none(), "heartbeats come by themselves");
}

#[test]
fn checksum_follows_the_docs_example_formatting() {
    // docs: price 45285.2 qty 0.00100000 → "452852" + "100000"
    let one = kr::checksum_of(&[], &[("45285.2", "0.00100000")]);
    let mut c: u32 = 0xFFFF_FFFF;
    for b in b"452852100000" { c ^= *b as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } }
    assert_eq!(one, !c);
    // CRC32 of "123456789" is the standard check value
    let mut c: u32 = 0xFFFF_FFFF;
    for b in b"123456789" { c ^= *b as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } }
    assert_eq!(!c, 0xCBF4_3926);
}

#[test]
fn book_snapshot_update_truncation_and_checksum() {
    let mut books = kr::Books::default();
    // a snapshot whose checksum is right: the check is on from then on
    let sum = kr::checksum_of(&[("100.1", "1.5")], &[("100.2", "2.0")]);
    let snap = format!(r#"{{"channel":"book","type":"snapshot","data":[{{"symbol":"BTC/USD","bids":[{{"price":100.1,"qty":1.5}}],"asks":[{{"price":100.2,"qty":2.0}}],"checksum":{sum},"timestamp":"2023-10-06T17:35:55.440295Z"}}]}}"#);
    let m = kr::parse_message(&mut books, &snap).unwrap();
    assert!(!m.resync);
    let Event::Book(b) = &m.events[0] else { panic!() };
    assert_eq!(b.kind, BookEventKind::Snapshot);
    assert_eq!(b.instrument.native_id(), "BTC-USD");
    assert_eq!(b.levels.len(), 2);
    assert_eq!((b.levels[0].side, b.levels[0].price), (Side::Bid, d("100.1")));
    // an update removing the ask with a wrong checksum: out of sync
    let upd = r#"{"channel":"book","type":"update","data":[{"symbol":"BTC/USD","bids":[],"asks":[{"price":100.2,"qty":0}],"checksum":1,"timestamp":"2023-10-06T17:35:56Z"}]}"#;
    let m = kr::parse_message(&mut books, upd).unwrap();
    assert!(m.resync);
    let Event::Book(b) = &m.events[0] else { panic!() };
    assert!(b.levels[0].size.is_zero());
    // more than the depth: the worst levels are dropped and reported as removed
    let mut levels = vec![];
    for i in 0..(kr::BOOK_DEPTH + 3) { levels.push(format!(r#"{{"price":{},"qty":1}}"#, 1000 - i)); }
    let big = format!(r#"{{"channel":"book","type":"snapshot","data":[{{"symbol":"ETH/USD","bids":[{}],"asks":[],"checksum":0}}]}}"#, levels.join(","));
    let mut books2 = kr::Books::default();
    let m = kr::parse_message(&mut books2, &big).unwrap();
    let Event::Book(b) = &m.events[0] else { panic!() };
    let removed: Vec<_> = b.levels.iter().filter(|l| l.size.is_zero()).collect();
    assert_eq!(removed.len(), 3);
    assert!(removed.iter().all(|l| l.price <= d("900")), "the lowest bids go");
    assert!(!m.resync, "a checksum that never matched leaves the check off (number text differs)");
}

#[test]
fn trades_heartbeats_and_errors() {
    let mut books = kr::Books::default();
    let t = r#"{"channel":"trade","type":"update","data":[{"symbol":"MATIC/USD","side":"sell","price":0.5147,"qty":6423.46326,"ord_type":"limit","trade_id":4665846,"timestamp":"2023-09-25T07:48:36.925533Z"}]}"#;
    let m = kr::parse_message(&mut books, t).unwrap();
    let Event::Trades { snapshot, trades } = &m.events[0] else { panic!() };
    assert!(!snapshot);
    assert_eq!(trades[0].instrument.native_id(), "MATIC-USD");
    assert_eq!((trades[0].price, trades[0].size), (d("0.5147"), d("6423.46326")));
    assert_eq!(trades[0].reported_side, Some(Side::Ask));
    assert_eq!(trades[0].trade_id, "4665846");
    assert_eq!(trades[0].ts_exchange, 1_695_628_116_925_533_000);
    let h = kr::parse_message(&mut books, r#"{"channel":"heartbeat"}"#).unwrap();
    assert!(matches!(h.events[0], Event::Heartbeat { .. }));
    assert!(kr::parse_message(&mut books, r#"{"method":"subscribe","success":false,"error":"Currency pair not supported"}"#).is_err());
    // quotes on every best bid / ask change, not only with trades
    assert!(kr::subscribe(Channel::Ticker, &["EVAA-USD"], true).unwrap().contains("\"event_trigger\":\"bbo\""));
    assert!(!kr::subscribe(Channel::Ticker, &["EVAA-USD"], false).unwrap().contains("event_trigger"));
    let tk = kr::tickers(r#"{"channel":"ticker","type":"update","data":[{"symbol":"BTC/USD","bid":100.1,"bid_qty":1,"ask":100.3,"ask_qty":2,"last":100.2,"volume":55.5}]}"#);
    assert_eq!(tk[0].0, "BTC-USD");
    assert_eq!((tk[0].1, tk[0].2, tk[0].4), (100.1, 100.3, 55.5));
}

#[test]
fn rest_pairs_ticker_products() {
    let pairs = r#"{"error":[],"result":{"XXBTZUSD":{"altname":"XBTUSD","wsname":"XBT/USD","base":"XXBT","quote":"ZUSD","pair_decimals":1,"lot_decimals":8,"ordermin":"0.0001","tick_size":"0.1","status":"online","leverage_buy":[2,3,4,5]},
        "ETHUSDC":{"altname":"ETHUSDC","wsname":"ETH/USDC","lot_decimals":8,"tick_size":"0.01","status":"cancel_only"},"WEIRD":{"altname":"X"}}}"#;
    let ps = kr::parse_asset_pairs(pairs).unwrap();
    assert_eq!(ps.len(), 2, "pairs without a websocket name are left out");
    let btc = ps.iter().find(|p| p.id == "BTC-USD").unwrap();
    assert_eq!((btc.key.as_str(), btc.base.as_str(), btc.quote.as_str(), btc.tick), ("XXBTZUSD", "BTC", "USD", Some(d("0.1"))));
    let tk = kr::parse_ticker(r#"{"error":[],"result":{"XXBTZUSD":{"c":["110.0","0.1"],"o":"100.0","v":["5","1234.5"]}}}"#).unwrap();
    let pr = kr::products(&ps, &tk);
    let b = pr.iter().find(|p| p.id == "BTC-USD").unwrap();
    assert_eq!((b.price, b.change_24h_pct, b.volume_24h), (Some(d("110.0")), Some(d("10")), Some(d("1234.5"))));
    assert_eq!(b.base_increment, Some(d("0.00000001")));
    assert!(pr.iter().find(|p| p.id == "ETH-USDC").unwrap().trading_disabled);
    // margin: the highest leverage of `leverage_buy`; a pair without the list has none
    assert_eq!((btc.leverage, b.max_leverage), (5, Some(5)));
    assert_eq!(pr.iter().find(|p| p.id == "ETH-USDC").unwrap().max_leverage, None);
    assert!(kr::parse_asset_pairs(r#"{"error":["EGeneral:Too many requests"]}"#).is_err());
}

#[test]
fn rest_candles_trades_depth() {
    let body = r#"{"error":[],"result":{"XXBTZUSD":[[1688671200,"30306.1","30306.2","30305.7","30305.7","30306.1","3.39243896",23],[1688671260,"30304.5","30304.5","30300.0","30300.0","30300.0","4.42996871",18]],"last":1688672160}}"#;
    let now = 1_688_671_290i128 * 1_000_000_000;
    let cs = kr::parse_ohlc("BTC-USD", Granularity::OneMinute, body, now, 300).unwrap();
    assert_eq!(cs.len(), 2);
    assert!(cs[0].complete && !cs[1].complete, "the last candle is still open");
    assert_eq!((cs[1].open, cs[1].low, cs[1].volume), (d("30304.5"), d("30300.0"), d("4.42996871")));
    // 2-hour candles from hourly ones
    let h = r#"{"error":[],"result":{"X":[[7200,"1","3","1","2","0","1",1],[10800,"2","5","2","4","0","2",1],[14400,"4","4","3","3","0","1",1]],"last":1}}"#;
    let two = kr::parse_ohlc("BTC-USD", Granularity::TwoHour, h, 100_000i128 * 1_000_000_000, 10).unwrap();
    assert_eq!(two.len(), 2);
    assert_eq!((two[0].start, two[0].open, two[0].high, two[0].close, two[0].volume), (7200i128 * 1_000_000_000, d("1"), d("5"), d("4"), d("3")));
    assert!(two[0].complete);
    let tr = r#"{"error":[],"result":{"XXBTZUSD":[["30243.40000","0.34507674",1688669597.8277369,"b","m","",61044952]],"last":"1688671969993150842"}}"#;
    let (t, last) = kr::parse_trades("BTC-USD", tr).unwrap();
    assert_eq!(t[0].ts_exchange, 1_688_669_597_827_736_900);
    assert_eq!((t[0].reported_side, t[0].trade_id.as_str()), (Some(Side::Bid), "61044952"));
    assert_eq!(last, Some(1_688_671_969_993_150_842));
    let dp = r#"{"error":[],"result":{"XXBTZUSD":{"asks":[["30384.10000","2.059",1688671659]],"bids":[["30297.00000","0.115",1688671656]]}}}"#;
    let (b, a) = kr::parse_depth(dp).unwrap();
    assert_eq!((b[0].0, a[0].1), (d("30297.00000"), d("2.059")));
}
