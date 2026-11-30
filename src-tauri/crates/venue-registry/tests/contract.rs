use domain_types::{ContractType, MarketType};
use venue_registry::manifests::{coinbase, default_registry, uniswap};
use venue_registry::*;

const PERP: Option<ContractType> = Some(ContractType::PerpetualStyle);

fn implemented(mut m: VenueManifest) -> VenueManifest { m.state = VenueState::Implemented; m }

#[test]
fn mvp_venues_register_and_split_into_columns() {
    let r = default_registry();
    assert_eq!(r.by_kind(VenueKind::Cex).iter().map(|m| m.id).collect::<Vec<_>>(), ["coinbase", "kraken"]);
    assert_eq!(r.by_kind(VenueKind::Dex).iter().map(|m| m.id).collect::<Vec<_>>(), ["uniswap"]);
}

#[test]
fn planned_venues_say_so_until_adapter_exists() {
    let r = default_registry();
    let ctx = AccessContext::default();
    assert_eq!(r.check("coinbase", MarketType::Spot, None, Action::ViewData(DataChannel::Level2), ctx), Err(Unavailable::Planned));
    assert_eq!(r.check("kraken", MarketType::Spot, None, Action::ViewData(DataChannel::Level2), ctx), Err(Unavailable::Planned));
    assert_eq!(r.check("binance", MarketType::Spot, None, Action::ViewData(DataChannel::Level2), ctx), Err(Unavailable::UnknownVenue));
}

#[test]
fn coinbase_public_data_without_credentials_trading_needs_auth_and_eligibility() {
    let mut r = Registry::new();
    r.register(implemented(coinbase()), None).unwrap();
    let anon = AccessContext::default();
    let authed = AccessContext { authenticated: true, ..Default::default() };
    let eligible = AccessContext { authenticated: true, cfm_eligible: true, ..Default::default() };
    // AC1: candles, trades, L2 without credentials
    for ch in [DataChannel::Candles, DataChannel::Trades, DataChannel::Level2] {
        assert_eq!(r.check("coinbase", MarketType::Spot, None, Action::ViewData(ch), anon), Ok(()));
    }
    assert_eq!(r.check("coinbase", MarketType::Spot, None, Action::PlaceOrder(OrderType::Limit), anon), Err(Unavailable::NeedsAuth));
    assert_eq!(r.check("coinbase", MarketType::Spot, None, Action::PlaceOrder(OrderType::Limit), authed), Ok(()));
    assert_eq!(r.check("coinbase", MarketType::Spot, None, Action::PlaceOrder(OrderType::Swap), authed), Err(Unavailable::NotSupported));
    assert_eq!(r.check("coinbase", MarketType::Spot, None, Action::UseFlag(OrderFlag::ReduceOnly), authed), Err(Unavailable::NotSupported));
    // missing futures permissions (AC4)
    assert_eq!(r.check("coinbase", MarketType::Futures, PERP, Action::PlaceOrder(OrderType::Limit), authed), Err(Unavailable::NeedsEligibility));
    assert_eq!(r.check("coinbase", MarketType::Futures, PERP, Action::PlaceOrder(OrderType::Limit), eligible), Ok(()));
    // futures data is public; market without contract type is a different market
    assert_eq!(r.check("coinbase", MarketType::Futures, PERP, Action::ViewData(DataChannel::Trades), anon), Ok(()));
    assert_eq!(r.check("coinbase", MarketType::Futures, None, Action::ViewData(DataChannel::Trades), anon), Err(Unavailable::NoMarket));
}

#[test]
fn uniswap_quotes_and_swaps_rules() {
    let mut r = Registry::new();
    r.register(implemented(uniswap()), None).unwrap();
    let anon = AccessContext::default();
    assert_eq!(r.check("uniswap", MarketType::DexSwap, None, Action::ViewData(DataChannel::PoolLiquidity), anon), Ok(()));
    assert_eq!(r.check("uniswap", MarketType::DexSwap, None, Action::ViewData(DataChannel::Level2), anon), Err(Unavailable::NotSupported));
    let wallet = AccessContext { authenticated: true, ..Default::default() };
    assert_eq!(r.check("uniswap", MarketType::DexSwap, None, Action::PlaceOrder(OrderType::Swap), wallet), Err(Unavailable::NeedsEligibility));
}

#[test]
fn every_reason_has_a_localization_key() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/blocks/localization/locales/");
    for loc in ["en-US", "ru-RU", "es-US"] {
        let text = std::fs::read_to_string(format!("{root}{loc}.json")).unwrap();
        for u in [Unavailable::UnknownVenue, Unavailable::Planned, Unavailable::NoMarket, Unavailable::NotSupported, Unavailable::NeedsAuth, Unavailable::NeedsEligibility] {
            assert!(text.contains(&format!("\"{}\"", u.message_key())), "{loc} lacks {}", u.message_key());
        }
    }
}

#[test]
fn invalid_manifests_are_refused() {
    let mut r = Registry::new();
    r.register(coinbase(), None).unwrap();
    assert_eq!(r.register(coinbase(), None), Err(ManifestError::Duplicate("coinbase")));

    let mut m = coinbase(); m.id = "Coin Base";
    assert!(matches!(validate_manifest(&m), Err(ManifestError::BadId(_))));
    let mut m = coinbase(); m.markets[0].market = MarketType::DexSwap;
    assert!(matches!(validate_manifest(&m), Err(ManifestError::DexMarketOnCex(_))));
    let mut m = uniswap(); m.chain_ids.clear();
    assert!(matches!(validate_manifest(&m), Err(ManifestError::DexWithoutChain(_))));
    let mut m = coinbase(); m.markets[1].contract = None;
    assert!(matches!(validate_manifest(&m), Err(ManifestError::FuturesWithoutContract(_))));
    let mut m = coinbase(); m.markets[0].trading_auth = None;
    assert!(matches!(validate_manifest(&m), Err(ManifestError::OrdersWithoutAuth(_))));
    let mut m = coinbase(); m.state = VenueState::Verified;
    assert!(matches!(validate_manifest(&m), Err(ManifestError::VerifiedWithoutDocsCheck(_))));
    let mut m = coinbase(); m.markets.push(m.markets[0].clone());
    assert!(matches!(validate_manifest(&m), Err(ManifestError::DuplicateMarket(_))));
}

struct FakeAdapter;
impl VenueAdapter for FakeAdapter { fn venue_id(&self) -> &'static str { "testex" } }

#[test]
fn a_new_venue_needs_only_registration() {
    // AC6: register a venue adapter through the extension point, nothing else edited.
    let mut r = default_registry();
    let mut m = implemented(coinbase());
    m.id = "testex";
    m.display_name = "Test Exchange";
    r.register(m, Some(Box::new(|| Box::new(FakeAdapter) as Box<dyn VenueAdapter>))).unwrap();
    assert_eq!(r.create_adapter("testex").unwrap().venue_id(), "testex");
    assert_eq!(r.by_kind(VenueKind::Cex).len(), 3);
    assert_eq!(r.check("testex", MarketType::Spot, None, Action::ViewData(DataChannel::Trades), AccessContext::default()), Ok(()));
}

#[test]
fn capability_matrix_doc_is_current() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/CAPABILITY_MATRIX.md");
    let generated = default_registry().generate_matrix();
    if std::env::var("UPDATE_MATRIX").is_ok() {
        std::fs::write(path, &generated).unwrap();
    }
    let on_disk = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(on_disk, generated, "docs/CAPABILITY_MATRIX.md is stale: run `UPDATE_MATRIX=1 cargo test -p venue-registry`");
}
