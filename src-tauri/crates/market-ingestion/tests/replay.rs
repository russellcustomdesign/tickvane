use domain_types::{BookEventKind, Decimal, InstrumentKey};
use market_ingestion::replay::{day_range, BookSampler, ReplayEvent, ReplayReader};
use market_ingestion::MarketSession;

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap() }

#[test]
fn sampler_writes_a_snapshot_then_only_changes() {
    let mut s = BookSampler::new(2, 60_000);
    let asks = vec![(d("101"), d("1")), (d("102"), d("2")), (d("103"), d("9"))];
    let bids = vec![(d("100"), d("3")), (d("99"), d("4"))];
    assert_eq!(s.sample(&asks, &bids, 0), ["S,bid,100,3", "S,bid,99,4", "S,ask,101,1", "S,ask,102,2"]);
    assert!(s.sample(&asks, &bids, 500).is_empty());
    let asks2 = vec![(d("101"), d("1.5")), (d("103"), d("9"))];
    let mut rows = s.sample(&asks2, &bids, 1000);
    rows.sort();
    assert_eq!(rows, ["U,ask,101,1.5", "U,ask,102,0", "U,ask,103,9"]);
    assert_eq!(s.sample(&asks2, &bids, 61_000).len(), 4, "full snapshot again after a minute");
}

#[test]
fn reader_merges_trades_and_book_in_time_order_and_drives_a_session() {
    let dir = std::env::temp_dir().join(format!("tickvane-replay-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ETH-USD")).unwrap();
    std::fs::write(dir.join("ETH-USD/2026-11-23.csv"), "ts_ms,trade_id,price,size,side\n1000,1,1722.98,0.1,buy\n3000,2,1723.10,0.2,sell\n").unwrap();
    std::fs::write(dir.join("ETH-USD/2026-11-23.book.csv"), "ts_ms,kind,side,price,size\n1000,S,bid,1722.90,5\n1000,S,ask,1723.00,4\n2000,U,ask,1723.00,0\n2000,U,ask,1723.10,1\n").unwrap();
    let key = InstrumentKey::spot("coinbase", "ETH-USD").unwrap();
    let mut r = ReplayReader::open(&dir, key.clone(), "ETH-USD", "2026-11-23").unwrap();
    assert!(r.has_book());
    let mut s = MarketSession::new(key.clone(), 60_000_000_000);
    let mut seen = vec![];
    while let Some(e) = r.next_event() {
        match &e {
            ReplayEvent::Book { event, .. } => { seen.push(format!("{}{}", if event.kind == BookEventKind::Snapshot { "S" } else { "U" }, event.levels.len())); s.on_book(event, e.ts_ms()); }
            ReplayEvent::Trade { trade, .. } => { seen.push(format!("T{}", trade.trade_id)); s.on_trades(std::slice::from_ref(trade), e.ts_ms()); }
        }
    }
    assert_eq!(seen, ["S2", "T1", "U2", "T2"]);
    assert!(s.book_synced());
    let (asks, bids) = s.book_levels(10);
    assert_eq!((asks, bids), (vec![(d("1723.10"), d("1"))], vec![(d("1722.90"), d("5"))]));
    assert_eq!(s.take_new_trades().len(), 2);
    assert_eq!(day_range(&dir, key.clone(), "ETH-USD", "2026-11-23").unwrap(), (1000, 3000));
    assert!(ReplayReader::open(&dir, key, "ETH-USD", "2026-11-22").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recorded_tail_takes_the_newest_trades_across_days() {
    use market_ingestion::replay::recorded_tail;
    let dir = std::env::temp_dir().join(format!("tickvane-tail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ETH-USD")).unwrap();
    std::fs::write(dir.join("ETH-USD/2026-11-22.csv"), "ts_ms,trade_id,price,size,side\n10,1,1,1,buy\n20,2,2,1,sell\n30,3,3,1,\n").unwrap();
    std::fs::write(dir.join("ETH-USD/2026-11-23.csv"), "ts_ms,trade_id,price,size,side\n40,4,4,1,buy\nbad,line\n50,5,5,1,buy\n").unwrap();
    std::fs::write(dir.join("ETH-USD/2026-11-23.book.csv"), "ts_ms,kind,side,price,size\n40,S,bid,1,1\n").unwrap();
    let key = InstrumentKey::spot("coinbase", "ETH-USD").unwrap();
    let ids = |v: Vec<domain_types::TradeEvent>| v.into_iter().map(|t| t.trade_id).collect::<Vec<_>>();
    assert_eq!(ids(recorded_tail(&dir, &key, "ETH-USD", 3)), ["3", "4", "5"]);
    assert_eq!(ids(recorded_tail(&dir, &key, "ETH-USD", 100)), ["1", "2", "3", "4", "5"]);
    assert!(recorded_tail(&dir, &key, "BTC-USD", 10).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
