//! Block `venue-registry` — contract v1. See docs/blocks/venue-registry/PROMPT.md.
//! Holds venue manifests (what each venue can do) and answers "is this action available, and if not, why".
//! No venue-specific logic lives here: adapters describe themselves through a manifest.

pub mod manifests;

use domain_types::{ContractType, MarketType};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VenueKind { Cex, Dex }

/// Lifecycle shown to the user. A venue stays Planned until its adapter is implemented (master §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VenueState { Planned, Implemented, Verified }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DataChannel { Products, Candles, Trades, Level2, Ticker, Heartbeats, Status, UserOrders, Quotes, PoolLiquidity, SwapHistory }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OrderType { Market, Limit, StopLimit, Bracket, Swap }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OrderFlag { PostOnly, ReduceOnly, ClosePosition }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Auth {
    /// Coinbase Developer Platform key, JWT per request.
    CdpJwt,
    /// API key header for quotes (Uniswap Trading API).
    ApiKey,
    /// The user's own wallet signs; the app never holds keys.
    WalletSignature,
}

/// Extra conditions the account must meet, checked by the adapter at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Requirement {
    /// Coinbase Financial Markets (US futures) access verified for the portfolio.
    CfmEligibility,
    /// Region / terms eligibility confirmed (e.g. Uniswap API terms).
    RegionEligibility,
}

/// How sure we are that a capability is real.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Evidence {
    /// Read in official docs, not yet exercised by our adapter.
    Documented,
    /// Exercised by adapter contract tests with recorded or sandbox data.
    Tested,
    /// Confirmed against the live venue with owner approval.
    LiveVerified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketCapabilities {
    pub market: MarketType,
    pub contract: Option<ContractType>,
    /// Data channels available without any credentials.
    pub public_data: BTreeSet<DataChannel>,
    /// Data channels that need `trading_auth` (e.g. own orders).
    pub private_data: BTreeSet<DataChannel>,
    pub order_types: BTreeSet<OrderType>,
    pub flags: BTreeSet<OrderFlag>,
    pub trading_auth: Option<Auth>,
    pub requirements: BTreeSet<Requirement>,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VenueManifest {
    pub id: &'static str,
    pub display_name: &'static str,
    pub kind: VenueKind,
    pub state: VenueState,
    pub regions: Vec<&'static str>,
    pub chain_ids: Vec<u64>,
    pub markets: Vec<MarketCapabilities>,
    pub docs: Vec<(&'static str, &'static str)>,
    /// Date the docs above were last checked (YYYY-MM-DD). Required for Verified.
    pub docs_checked: Option<&'static str>,
}

/// What the user or engine wants to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ViewData(DataChannel),
    PlaceOrder(OrderType),
    UseFlag(OrderFlag),
}

/// Runtime facts about the current account, supplied by the caller.
#[derive(Debug, Clone, Copy, Default)]
pub struct AccessContext {
    pub authenticated: bool,
    pub cfm_eligible: bool,
    pub region_eligible: bool,
}

/// Why an action is unavailable. `message_key()` maps to localization (`venue.unavailable.*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    UnknownVenue,
    Planned,
    NoMarket,
    NotSupported,
    NeedsAuth,
    NeedsEligibility,
}

impl Unavailable {
    pub fn message_key(&self) -> &'static str {
        match self {
            Unavailable::UnknownVenue => "venue.unavailable.unknown_venue",
            Unavailable::Planned => "venue.unavailable.planned",
            Unavailable::NoMarket => "venue.unavailable.no_market",
            Unavailable::NotSupported => "venue.unavailable.not_supported",
            Unavailable::NeedsAuth => "venue.unavailable.needs_auth",
            Unavailable::NeedsEligibility => "venue.unavailable.needs_eligibility",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    BadId(&'static str),
    Duplicate(&'static str),
    NoMarkets(&'static str),
    DexMarketOnCex(&'static str),
    CexMarketOnDex(&'static str),
    DexWithoutChain(&'static str),
    FuturesWithoutContract(&'static str),
    OrdersWithoutAuth(&'static str),
    VerifiedWithoutDocsCheck(&'static str),
    DuplicateMarket(&'static str),
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn validate_manifest(m: &VenueManifest) -> Result<(), ManifestError> {
    if !valid_id(m.id) { return Err(ManifestError::BadId(m.id)); }
    if m.markets.is_empty() { return Err(ManifestError::NoMarkets(m.id)); }
    let mut seen = BTreeSet::new();
    for mk in &m.markets {
        if !seen.insert((mk.market, mk.contract)) { return Err(ManifestError::DuplicateMarket(m.id)); }
        match (m.kind, mk.market) {
            (VenueKind::Cex, MarketType::DexSwap) => return Err(ManifestError::DexMarketOnCex(m.id)),
            (VenueKind::Dex, MarketType::Spot | MarketType::Futures) => return Err(ManifestError::CexMarketOnDex(m.id)),
            _ => {}
        }
        if mk.market == MarketType::Futures && mk.contract.is_none() { return Err(ManifestError::FuturesWithoutContract(m.id)); }
        if (!mk.order_types.is_empty() || !mk.private_data.is_empty()) && mk.trading_auth.is_none() {
            return Err(ManifestError::OrdersWithoutAuth(m.id));
        }
    }
    if m.kind == VenueKind::Dex && m.chain_ids.is_empty() { return Err(ManifestError::DexWithoutChain(m.id)); }
    if m.state == VenueState::Verified && m.docs_checked.is_none() { return Err(ManifestError::VerifiedWithoutDocsCheck(m.id)); }
    Ok(())
}

/// Adapter side of the contract. Concrete adapters live in their own crates.
pub trait VenueAdapter: Send {
    fn venue_id(&self) -> &'static str;
}

pub type AdapterFactory = Box<dyn Fn() -> Box<dyn VenueAdapter> + Send + Sync>;

#[derive(Default)]
pub struct Registry {
    venues: BTreeMap<&'static str, (VenueManifest, Option<AdapterFactory>)>,
}

impl Registry {
    pub fn new() -> Registry { Registry::default() }

    /// The only step needed to add a venue (master §3 "Adapter boundaries").
    pub fn register(&mut self, manifest: VenueManifest, factory: Option<AdapterFactory>) -> Result<(), ManifestError> {
        validate_manifest(&manifest)?;
        if self.venues.contains_key(manifest.id) { return Err(ManifestError::Duplicate(manifest.id)); }
        self.venues.insert(manifest.id, (manifest, factory));
        Ok(())
    }

    pub fn manifest(&self, id: &str) -> Option<&VenueManifest> { self.venues.get(id).map(|v| &v.0) }

    /// Venues for the welcome screen: CEX column and DEX column, sorted by display name.
    pub fn by_kind(&self, kind: VenueKind) -> Vec<&VenueManifest> {
        let mut v: Vec<_> = self.venues.values().map(|v| &v.0).filter(|m| m.kind == kind).collect();
        v.sort_by_key(|m| m.display_name);
        v
    }

    pub fn capabilities(&self, venue: &str, market: MarketType, contract: Option<ContractType>) -> Option<&MarketCapabilities> {
        self.manifest(venue)?.markets.iter().find(|m| m.market == market && m.contract == contract)
    }

    pub fn create_adapter(&self, venue: &str) -> Option<Box<dyn VenueAdapter>> {
        self.venues.get(venue)?.1.as_ref().map(|f| f())
    }

    /// Single answer for UI and engine: allowed, or the reason it is not.
    pub fn check(&self, venue: &str, market: MarketType, contract: Option<ContractType>, action: Action, ctx: AccessContext) -> Result<(), Unavailable> {
        let m = self.manifest(venue).ok_or(Unavailable::UnknownVenue)?;
        if m.state == VenueState::Planned { return Err(Unavailable::Planned); }
        let c = self.capabilities(venue, market, contract).ok_or(Unavailable::NoMarket)?;
        let needs_trading = match action {
            Action::ViewData(ch) if c.public_data.contains(&ch) => false,
            Action::ViewData(ch) if c.private_data.contains(&ch) => true,
            Action::ViewData(_) => return Err(Unavailable::NotSupported),
            Action::PlaceOrder(t) => { if !c.order_types.contains(&t) { return Err(Unavailable::NotSupported); } true }
            Action::UseFlag(f) => { if !c.flags.contains(&f) { return Err(Unavailable::NotSupported); } true }
        };
        if needs_trading {
            if !ctx.authenticated { return Err(Unavailable::NeedsAuth); }
            for r in &c.requirements {
                let ok = match r { Requirement::CfmEligibility => ctx.cfm_eligible, Requirement::RegionEligibility => ctx.region_eligible };
                if !ok { return Err(Unavailable::NeedsEligibility); }
            }
        }
        Ok(())
    }

    /// Markdown capability matrix (docs/CAPABILITY_MATRIX.md is generated from this).
    pub fn generate_matrix(&self) -> String {
        let mut s = String::from("# Venue capability matrix\n\nGenerated from venue manifests (`src-tauri/crates/venue-registry`). Do not edit by hand.\n\n");
        s.push_str("Evidence: Documented = read in official docs, not yet exercised by our adapter; Tested = adapter contract tests; LiveVerified = checked on the real venue with owner approval.\n\n");
        s.push_str("| Venue | State | Market | Public data | Private data | Order types | Flags | Auth | Requirements | Evidence |\n|---|---|---|---|---|---|---|---|---|---|\n");
        for (m, _) in self.venues.values() {
            for c in &m.markets {
                let market = match c.contract { Some(ct) => format!("{} ({})", c.market.as_str(), ct.as_str()), None => c.market.as_str().to_string() };
                let j = |v: Vec<String>| if v.is_empty() { "—".to_string() } else { v.join(", ") };
                let _ = writeln!(s, "| {} | {:?} | {} | {} | {} | {} | {} | {} | {} | {:?} |",
                    m.display_name, m.state, market,
                    j(c.public_data.iter().map(|x| format!("{x:?}")).collect()),
                    j(c.private_data.iter().map(|x| format!("{x:?}")).collect()),
                    j(c.order_types.iter().map(|x| format!("{x:?}")).collect()),
                    j(c.flags.iter().map(|x| format!("{x:?}")).collect()),
                    c.trading_auth.map(|a| format!("{a:?}")).unwrap_or_else(|| "—".into()),
                    j(c.requirements.iter().map(|x| format!("{x:?}")).collect()),
                    c.evidence);
            }
        }
        s.push_str("\n## Sources\n");
        for (m, _) in self.venues.values() {
            let _ = writeln!(s, "- {} (docs checked: {})", m.display_name, m.docs_checked.unwrap_or("not yet"));
            for (label, url) in &m.docs { let _ = writeln!(s, "  - {label}: {url}"); }
        }
        s
    }
}

pub const CONTRACT_VERSION: u32 = 1;
