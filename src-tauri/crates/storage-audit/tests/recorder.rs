use storage_audit::recorder::{utc_date, TradeRecorder, HEADER};

#[test]
fn utc_dates() {
    assert_eq!(utc_date(0), (1970, 1, 1));
    assert_eq!(utc_date(1_795_402_800_000), (2026, 11, 23));
    assert_eq!(utc_date(951_782_400_000), (2000, 2, 29));
    assert_eq!(utc_date(-1), (1969, 12, 31));
}

#[test]
fn one_file_per_pair_and_day_with_header() {
    let dir = std::env::temp_dir().join(format!("tickvane-rec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut r = TradeRecorder::new(&dir);
    r.write("BTC-USD", 1_795_402_800_000, "1", "60000.5", "0.01", "buy").unwrap();
    r.write("BTC-USD", 1_795_402_801_000, "2,x", "60001", "0.02", "sell").unwrap();
    r.write("BTC-USD", 1_795_402_800_000 + 86_400_000, "3", "61000", "0.1", "").unwrap();
    r.write("ETH-USD", 1_795_402_800_000, "9", "3000", "1", "buy").unwrap();
    assert!(r.write("../evil", 0, "1", "1", "1", "").is_err());
    r.flush().unwrap();
    let day1 = std::fs::read_to_string(dir.join("BTC-USD").join("2026-11-23.csv")).unwrap();
    assert_eq!(day1, format!("{HEADER}\n1795402800000,1,60000.5,0.01,buy\n1795402801000,2x,60001,0.02,sell\n"));
    assert!(dir.join("BTC-USD").join("2026-11-24.csv").exists());
    assert!(dir.join("ETH-USD").join("2026-11-23.csv").exists());
    assert!(r.size_on_disk() > 100);
}

#[test]
fn book_rows_go_to_their_own_file_and_old_days_are_pruned() {
    let dir = std::env::temp_dir().join(format!("tickvane-rec-book-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut r = TradeRecorder::new(&dir);
    let day1 = 1_795_000_000_000; // 2026-11-18 UTC
    let day2 = day1 + 5 * 86_400_000;
    r.write("BTC-USD", day1, "1", "100", "1", "buy").unwrap();
    r.write_book("BTC-USD", day1, &["S,bid,99,2".into(), "S,ask,101,3".into()]).unwrap();
    r.write_book("BTC-USD", day2, &["U,bid,99,0".into()]).unwrap();
    r.flush().unwrap();
    let book1 = std::fs::read_to_string(dir.join("BTC-USD/2026-11-18.book.csv")).unwrap();
    assert_eq!(book1, format!("{}\n{day1},S,bid,99,2\n{day1},S,ask,101,3\n", storage_audit::recorder::BOOK_HEADER));
    let days = r.days();
    assert_eq!(days.iter().map(|d| (d.day.as_str(), d.trade_bytes > 0, d.book_bytes > 0)).collect::<Vec<_>>(), [("2026-11-23", false, true), ("2026-11-18", true, true)]);
    assert_eq!(r.prune(3, day2).unwrap(), 2);
    assert_eq!(r.days().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
