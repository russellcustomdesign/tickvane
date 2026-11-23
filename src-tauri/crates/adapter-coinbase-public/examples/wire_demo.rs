//! Prints one UI snapshot (wire JSON) built from the hand-made fixture. Used for UI previews without a network.
use adapter_coinbase_public::{parse_message, Event};
use domain_types::InstrumentKey;
use market_ingestion::{wire, MarketSession};

fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/coinbase/ws/session_btc_usd.jsonl");
    let text = std::fs::read_to_string(path).unwrap();
    let mut s = MarketSession::new(InstrumentKey::spot("coinbase", "BTC-USD").unwrap(), 60_000_000_000);
    let now = 1_795_377_665_000;
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let m = parse_message(line).unwrap();
        for ev in m.events {
            match ev { Event::Book(b) => s.on_book(&b, now), Event::Trades { trades, .. } => s.on_trades(&trades, now), _ => {} }
        }
    }
    println!("{}", wire::snapshot_json("coinbase:spot:BTC-USD", "fixture", &s.snapshot(20, now + 100, 5_000, 500), None));
}
