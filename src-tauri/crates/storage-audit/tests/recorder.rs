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
