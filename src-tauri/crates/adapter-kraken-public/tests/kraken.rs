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

// ── private REST (step 3): signing and answers ──
#[test]
fn private_sign_matches_kraken_docs_example() {
    use adapter_kraken_public::private as p;
    // docs.kraken.com «Spot REST Authentication», the worked example
    let secret = p::secret_of("kQH5HW/8p1uGOVjbgWA7FunAmGO8lsSUXNsu3eow76sz84Q18fWxnyRzBHCd3pd5nE9qa99HAZtuZuj6F1huXg==").unwrap();
    let body = "nonce=1616492376594&ordertype=limit&pair=XBTUSD&price=37500&type=buy&volume=1.25";
    assert_eq!(p::sign("/0/private/AddOrder", "1616492376594", body, &secret), "4/dpxb3iT4tp/ZCVEwSnEsLxx0bqyhLpdfOpc6fn7OR8+UClSV5n9E6aSS8MPtnRfp32bAb0nmbRn6H8ndwLUQ==");
    // SHA-256 test vector, base64
    assert_eq!(p::sha256(b"abc").iter().map(|b| format!("{b:02x}")).collect::<String>(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(p::b64(b"Ma"), "TWE=");
    assert!(p::secret_of("abc").is_err());
}

#[test]
fn private_answers_parse() {
    use adapter_kraken_public::private as p;
    assert!(p::result(r#"{"error":["EAPI:Invalid key"]}"#).unwrap_err().starts_with("unauthorized"));
    assert!(p::result(r#"{"error":["EGeneral:Permission denied"]}"#).unwrap_err().starts_with("forbidden"));
    let r = p::result(r#"{"error":[],"result":{"XXBT":{"balance":"0.5","hold_trade":"0.1"},"ZUSD":{"balance":"100.25","hold_trade":"0"},"SOL":{"balance":"0","hold_trade":"0"}}}"#).unwrap();
    assert_eq!(p::balances(&r), vec![("BTC".into(), "0.4".into(), "0.1".into()), ("USD".into(), "100.25".into(), "0".into())]);
    let r = p::result(r#"{"error":[],"result":{"open":{"OABC-1":{"status":"open","opentm":1764950000.5,"userref":7476686,"vol":"0.01","vol_exec":"0","price":"0","fee":"0","descr":{"pair":"XBTUSD","type":"buy","ordertype":"limit","price":"90000.0"}}}}}"#).unwrap();
    let o = &p::orders(&r, "open")[0];
    assert_eq!((o.id.as_str(), o.pair_alt.as_str(), o.side.as_str(), o.kind.as_str(), o.price.as_str(), o.status.as_str(), o.ours), ("OABC-1", "XBTUSD", "BUY", "limit_limit_gtc", "90000.0", "OPEN", true));
    assert_eq!(p::iso(1764950000.5), "2025-12-05T15:53:20Z");
    assert_eq!(p::add_order_form("XXBTZUSD", "buy", "limit", "0.01", "90000", true, false).unwrap(), "ordertype=limit&type=buy&volume=0.01&pair=XXBTZUSD&userref=7476686&price=90000&oflags=post");
    assert_eq!(p::txid(&p::result(r#"{"error":[],"result":{"txid":["OUF4EM-FRGI2-MQMWZD"]}}"#).unwrap()).as_deref(), Some("OUF4EM-FRGI2-MQMWZD"));
}

// ── futures (step 4): the Derivatives WebSocket and REST, examples of docs.kraken.com ──
#[test]
fn futures_ws_and_rest_parse() {
    use adapter_coinbase_public::{Channel, Event};
    use adapter_kraken_public::futures as kf;
    assert!(kf::is_futures("PF_XBTUSD") && kf::is_perp("PF_XBTUSD") && !kf::is_perp("FF_XBTUSD_251226") && !kf::is_futures("BTC-USD"));
    assert_eq!(kf::base_quote("PF_XBTUSD"), ("BTC".to_string(), "USD".to_string()));
    assert_eq!(kf::base_quote("FF_ETHUSD_251226"), ("ETH".to_string(), "USD".to_string()));
    assert_eq!(kf::subscribe(Channel::MarketTrades, &["PF_XBTUSD"], true).unwrap(), r#"{"event":"subscribe","feed":"trade","product_ids":["PF_XBTUSD"]}"#);
    let m = kf::parse_message(r#"{"feed":"book_snapshot","product_id":"PF_XBTUSD","timestamp":1612269825817,"seq":326072249,"tickSize":null,"bids":[{"price":34892.5,"qty":6385}],"asks":[{"price":34911.5,"qty":20598}]}"#).unwrap();
    let Event::Book(b) = &m.events[0] else { panic!() };
    assert_eq!((b.levels.len(), b.levels[0].price.to_string(), b.levels[1].size.to_string()), (2, "34892.5".to_string(), "20598".to_string()));
    let m = kf::parse_message(r#"{"feed":"book","product_id":"PF_XBTUSD","side":"sell","seq":326094134,"price":34981,"qty":0,"timestamp":1612269953629}"#).unwrap();
    let Event::Book(b) = &m.events[0] else { panic!() };
    assert!(b.levels[0].size.is_zero());
    let m = kf::parse_message(r#"{"feed":"trade_snapshot","product_id":"PF_XBTUSD","trades":[{"feed":"trade","product_id":"PF_XBTUSD","uid":"b","side":"sell","type":"fill","seq":655508,"time":1612269657781,"qty":440,"price":34893},{"feed":"trade","product_id":"PF_XBTUSD","uid":"a","side":"buy","type":"fill","seq":655507,"time":1612269657000,"qty":1,"price":34890}]}"#).unwrap();
    let Event::Trades { snapshot: true, trades } = &m.events[0] else { panic!() };
    assert_eq!((trades.len(), trades[0].trade_id.as_str(), trades[1].ts_exchange), (2, "a", 1_612_269_657_781_000_000));
    assert!(matches!(kf::parse_message(r#"{"event":"subscribed","feed":"trade","product_ids":["PF_XBTUSD"]}"#).unwrap().events[0], Event::Subscriptions));
    // tickers + instruments → products (only linear USD contracts)
    let ins = kf::parse_instruments(r#"{"result":"success","instruments":[{"symbol":"PF_XBTUSD","tickSize":1,"contractSize":1,"contractValueTradePrecision":4,"tradeable":true},{"symbol":"pf_ethusd","tickSize":0.1,"contractSize":1}]}"#).unwrap();
    let ps = kf::products(&ins, r#"{"result":"success","tickers":[{"symbol":"PF_XBTUSD","last":90000,"markPrice":90010,"vol24h":1200.5,"openInterest":3000,"relativeFundingRate":1.2e-5,"change24h":-1.234,"suspended":false},{"symbol":"PI_XBTUSD","last":1}]}"#).unwrap();
    assert_eq!(ps.len(), 1);
    assert_eq!(ps[0].base_increment.map(|d| d.to_string()), Some("0.0001".to_string()));
    assert_eq!((ps[0].base.as_str(), ps[0].market.as_str(), ps[0].funding_rate.as_ref().map(|d| d.to_string())), ("BTC", "futures", Some("0.0000120000".to_string())));
    // candles: 2 h from 1 h
    let cs = kf::parse_candles("PF_XBTUSD", adapter_coinbase_public::rest::Granularity::TwoHour,
        r#"{"candles":[{"time":1764900000000,"open":"1","high":"3","low":"1","close":"2","volume":5},{"time":1764903600000,"open":"2","high":"4","low":"0.5","close":"3","volume":7}],"more_candles":false}"#, 1_864_900_000_000_000_000).unwrap();
    assert_eq!(cs.len(), 1);
    assert_eq!((cs[0].high.to_string(), cs[0].low.to_string(), cs[0].close.to_string(), cs[0].volume.to_string()), ("4".into(), "0.5".into(), "3".into(), "12".into()));
    let (b, a) = kf::parse_orderbook(r#"{"result":"success","orderBook":{"bids":[[89990,2],[90000,1]],"asks":[[90020,3],[90010,4]]}}"#).unwrap();
    assert_eq!((b[0].0.to_string(), a[0].0.to_string()), ("90000".into(), "90010".into()));
}

#[test]
fn futures_history_page() {
    use adapter_kraken_public::futures as kf;
    let (t, oldest) = kf::parse_history("PF_XBTUSD", r#"{"result":"success","history":[{"time":"2026-12-06T10:00:01.500Z","trade_id":2,"price":90010,"size":"0.5","side":"sell","type":"fill","uid":"u2"},{"time":"2026-12-06T10:00:00.250Z","trade_id":1,"price":90000,"size":"1","side":"buy","type":"fill","uid":"u1"}]}"#).unwrap();
    assert_eq!((t.len(), t[0].trade_id.as_str(), oldest.as_deref()), (2, "u1", Some("2026-12-06T10:00:00.250Z")));
    assert_eq!(t[1].ts_exchange - t[0].ts_exchange, 1_250_000_000);
    assert!(kf::history_url("PF_XBTUSD", Some("2026-12-06T10:00:00.250Z")).ends_with("lastTime=2026-12-06T10%3A00%3A00.250Z"));
}

// Kraken Futures private (2026-12-06): Authent of the docs' inputs (postData, nonce, endpointPath, secret), computed
// independently with Python's hashlib / hmac
#[test]
fn futures_private_sign_and_answers() {
    use adapter_kraken_public::fprivate as fp;
    let s = fp::secret_of("rttp4AzwRfYEdQ7R7X8Z/04Y4TZPa97pqCypi3xXxAqftygftnI6H9yGV+OcUOOJeFtZkr8mVwbAndU3Kz4Q+eG").unwrap();
    assert_eq!(fp::authent("symbol=fi_xbtusd_180615", "1415957147987", "/api/v3/orderbook", &s),
        "DqUyz8Wh/72af7dimSXHw91IFxrAriTgVodyg2s67PU2mVStwLDQak+uIoCtfb43XONq0xVAp+vm5dqnhFAB1Q==");
    assert_eq!(fp::send_order_query("PF_XBTUSD", "sell", "market", "0.001", "90000", false, true, "tv-1").unwrap(),
        "orderType=mkt&symbol=PF_XBTUSD&side=sell&size=0.001&reduceOnly=true&cliOrdId=tv-1");
    assert_eq!(fp::send_order_query("PF_XBTUSD", "buy", "limit", "1", "89000.5", true, false, "").unwrap(), "orderType=post&symbol=PF_XBTUSD&side=buy&size=1&limitPrice=89000.5");
    let j = fp::result(r#"{"result":"success","sendStatus":{"order_id":"61ca5732-3478-42fe-8362-abbfd9465294","status":"placed","receivedTime":"2016-02-25T09:45:53.601Z"}}"#).unwrap();
    assert_eq!(fp::sent(&j).unwrap(), "61ca5732-3478-42fe-8362-abbfd9465294");
    let j = fp::result(r#"{"result":"success","sendStatus":{"status":"insufficientAvailableFunds"}}"#).unwrap();
    assert!(fp::sent(&j).unwrap_err().starts_with("insufficient_funds"));
    assert!(fp::result(r#"{"result":"error","error":"authenticationError"}"#).unwrap_err().starts_with("unauthorized"));
    let j = fp::result(r#"{"result":"success","openPositions":[{"side":"short","symbol":"pf_xbtusd","price":90000,"fillTime":"2026-12-06T10:00:00Z","size":0.002,"unrealizedFunding":-0.01}]}"#).unwrap();
    assert_eq!(fp::open_positions(&j)[0], fp::FPos { symbol: "PF_XBTUSD".into(), side: "SHORT".into(), size: "0.002".into(), entry: "90000".into(), funding: "-0.01".into() });
    let j = fp::result(r#"{"result":"success","openOrders":[{"order_id":"a-b","symbol":"PF_XBTUSD","side":"buy","orderType":"lmt","limitPrice":7200,"unfilledSize":1501,"receivedTime":"2019-09-05T16:33:50.734Z","status":"untouched","filledSize":0,"reduceOnly":false}]}"#).unwrap();
    assert_eq!((fp::open_orders(&j)[0].size.as_str(), fp::open_orders(&j)[0].kind.as_str()), ("1501", "limit_limit_gtc"));
    let j = fp::result(r#"{"result":"success","accounts":{"flex":{"type":"multiCollateralMarginAccount","portfolioValue":120.5,"availableMargin":100,"totalUnrealized":-1.2,"initialMargin":20}}}"#).unwrap();
    assert_eq!(fp::flex(&j).unwrap()[0], "120.5");
}

#[test]
fn spot_margin_form_and_positions() {
    use adapter_kraken_public::private as kp;
    let f = kp::add_order_form("XXBTZUSD", "sell", "market", "0.001", "90000", false, false).unwrap();
    assert!(kp::with_margin(&f, 3, false).ends_with("&leverage=3"));
    assert!(kp::with_margin(&f, 3, true).ends_with("&leverage=3&reduce_only=true"));
    assert_eq!(kp::with_margin(&f, 1, false), f);
    let r = kp::result(r#"{"error":[],"result":{"TF5GVO-T7ZZ2-6NBKBI":{"ordertxid":"OLWNFG","pair":"XXBTZUSD","time":1605280097.8,"type":"sell","ordertype":"market","cost":"90.0","fee":"0.36","vol":"0.001","vol_closed":"0.0000","margin":"30.0","net":"-0.25","misc":"","oflags":""}}}"#).unwrap();
    let p = kp::margin_positions(&r);
    assert_eq!((p[0].side.as_str(), p[0].vol.as_str(), p[0].pair_alt.as_str(), p[0].net.as_str()), ("SHORT", "0.001", "XXBTZUSD", "-0.25"));
    assert_eq!(p[0].lev, 3);
}
