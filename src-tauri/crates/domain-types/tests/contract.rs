//! Contract tests for block `domain-types`. Shared vectors live in fixtures/domain-types.

use domain_types::*;
use std::collections::HashSet;

fn vectors() -> Vec<Vec<String>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/domain-types/decimal_vectors.tsv");
    std::fs::read_to_string(path)
        .expect("vectors file")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split('\t').map(|s| s.to_string()).collect())
        .collect()
}

fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap_or_else(|e| panic!("parse {s}: {e}")) }

fn scale_mode(arg: &str) -> (u32, Rounding) {
    let (s, m) = arg.split_once(':').unwrap();
    (s.parse().unwrap(), Rounding::parse(m).unwrap())
}

fn show(r: Result<Decimal, DecimalError>) -> String {
    match r { Ok(v) => v.to_string(), Err(e) => format!("ERR:{e}") }
}

#[test]
fn shared_decimal_vectors() {
    let v = vectors();
    assert!(v.len() >= 50, "expected the full vector set, got {}", v.len());
    let mut failures = vec![];
    for row in &v {
        let (op, a, b, arg, want) = (&row[0], &row[1], &row[2], &row[3], &row[4]);
        let got = match op.as_str() {
            // "-" alone is a real parse input here (must fail).
            "parse" => show(Decimal::parse(a)),
            "add" => show(d(a).add(&d(b))),
            "sub" => show(d(a).sub(&d(b))),
            "mul" => show(d(a).mul(&d(b))),
            "cmp" => (d(a).cmp(&d(b)) as i8).to_string(),
            "round" => { let (s, m) = scale_mode(arg); show(d(a).round(s, m)) }
            "quantize" => show(d(a).quantize(&d(b), Rounding::parse(arg).unwrap())),
            "div" => { let (s, m) = scale_mode(arg); show(d(a).div(&d(b), s, m)) }
            "normalize" => d(a).normalize().to_string(),
            other => panic!("unknown op {other}"),
        };
        if &got != want {
            failures.push(format!("{op} {a} {b} {arg}: want {want}, got {got}"));
        }
    }
    assert!(failures.is_empty(), "vector failures:\n{}", failures.join("\n"));
}

#[test]
fn decimal_equality_and_hash_ignore_trailing_zeros() {
    let mut set = HashSet::new();
    set.insert(d("1.50"));
    assert!(set.contains(&d("1.5")));
    assert_eq!(d("0.000"), Decimal::ZERO);
}

#[test]
fn decimal_parse_display_roundtrip_property() {
    // Deterministic pseudo-random property test (no external crates).
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..20_000 {
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        let mant = (x as i64 as i128) % 1_000_000_000_000_000;
        let scale = (x >> 59) as u32 % 13;
        let v = Decimal::new(mant, scale).unwrap();
        let s = v.to_string();
        let back = Decimal::parse(&s).unwrap();
        assert_eq!(back.to_string(), s, "roundtrip {s}");
        // a + b - b == a, exactly
        let b = Decimal::new((x >> 3) as i128 % 10_000_000, 4).unwrap();
        assert_eq!(v.add(&b).unwrap().sub(&b).unwrap(), v);
        // rounding never moves more than one unit of the target scale
        let r = v.round(2, Rounding::HalfEven).unwrap();
        let diff = v.sub(&r).unwrap();
        assert!(diff.mantissa().abs() <= 10i128.pow(diff.scale()) / 100, "{s} -> {r}");
    }
}

#[test]
fn price_and_size_are_distinct_types() {
    let p = Price::parse("65000.01").unwrap();
    let s = Size::parse("0.002").unwrap();
    assert_eq!(p.value().mul(&s.value()).unwrap().to_string(), "130.00002");
}

#[test]
fn instrument_key_roundtrip_and_rules() {
    for s in ["coinbase:spot:BTC-USD", "coinbase:futures:perp-style:BIP-20DEC30-CDE", "coinbase:futures:dated:BIT-26DEC25-CDE",
              "uniswap:dex-swap:1:0x88e6a0c2ddd26feeb64f039a2c41296fcb3f5640"] {
        let k = InstrumentKey::parse(s).unwrap();
        assert_eq!(k.to_string(), s);
    }
    let a = InstrumentKey::parse("uniswap:dex-swap:1:0xABCDEF").unwrap();
    let b = InstrumentKey::parse("uniswap:dex-swap:1:0xabcdef").unwrap();
    assert_eq!(a, b, "EVM addresses compare case-insensitively");
    assert_eq!(InstrumentKey::new("coinbase", MarketType::Futures, None, None, "X"), Err(InstrumentKeyError::MissingContractType));
    assert_eq!(InstrumentKey::new("uniswap", MarketType::DexSwap, None, None, "0x1"), Err(InstrumentKeyError::MissingChainId));
    assert_eq!(InstrumentKey::new("Coinbase", MarketType::Spot, None, None, "BTC-USD"), Err(InstrumentKeyError::BadVenue));
    assert_eq!(InstrumentKey::new("coinbase", MarketType::Spot, None, None, "BTC USD"), Err(InstrumentKeyError::BadNativeId));
    assert!(InstrumentKey::parse("coinbase:spot").is_err());
    // Unknown market from a newer contract is kept as Unknown and rejected for construction, not silently mapped.
    assert_eq!(MarketType::parse("options"), MarketType::Unknown);
}

#[test]
fn envelope_latency_and_map() {
    let e = Envelope { source: DataSource::Fixture("t".into()), ts_exchange: Some(1_000_000_000), ts_received: 1_150_000_000, seq: Some(7), payload: 2 };
    assert_eq!(e.latency_ms(), Some(150));
    let e2 = e.map(|v| v * 10);
    assert_eq!((e2.payload, e2.seq, e2.source.kind()), (20, Some(7), "fixture"));
}

#[test]
fn venue_error_keeps_provider_details() {
    let e = VenueError::new(ErrorCode::InsufficientFunds, "coinbase").with_provider("INSUFFICIENT_FUND", "Insufficient balance");
    assert_eq!(e.message_key(), "error.venue.insufficient_funds");
    assert_eq!(e.provider_code.as_deref(), Some("INSUFFICIENT_FUND"));
    assert!(!e.retryable);
    assert!(VenueError::new(ErrorCode::Timeout, "coinbase").retryable);
    let keys: HashSet<_> = ErrorCode::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(keys.len(), ErrorCode::ALL.len());
}

#[test]
fn ulids_are_unique_sortable_and_parse() {
    let ids: Vec<IntentId> = (0..10_000).map(|_| IntentId::new()).collect();
    for w in ids.windows(2) {
        assert!(w[0] < w[1], "monotonic");
    }
    let s = ids[0].to_string();
    assert!(s.starts_with("int_") && s.len() == 30);
    assert_eq!(IntentId::parse(&s), Some(ids[0]));
    assert_eq!(ClientOrderId::parse(&s), None, "prefix is checked");
    assert_eq!(Ulid::parse("8ZZZZZZZZZZZZZZZZZZZZZZZZZ"), None, "overflow rejected");
}
