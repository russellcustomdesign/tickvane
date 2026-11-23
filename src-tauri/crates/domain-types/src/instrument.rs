//! Instrument identity: venue + market type (+ contract type) + native id (+ chain id).
//! Canonical text form: `venue:market[:contract]:[chain_id:]native_id`.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MarketType {
    Spot,
    Futures,
    /// On-chain AMM swap (Uniswap and similar).
    DexSwap,
    /// Value received from a newer contract version; must be handled, never dropped.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContractType {
    /// Short-dated futures with expiry.
    Dated,
    /// Long-dated perpetual-style contracts (US).
    PerpetualStyle,
    Unknown,
}

impl MarketType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MarketType::Spot => "spot",
            MarketType::Futures => "futures",
            MarketType::DexSwap => "dex-swap",
            MarketType::Unknown => "unknown",
        }
    }
    pub fn parse(s: &str) -> MarketType {
        match s {
            "spot" => MarketType::Spot,
            "futures" => MarketType::Futures,
            "dex-swap" => MarketType::DexSwap,
            _ => MarketType::Unknown,
        }
    }
}

impl ContractType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ContractType::Dated => "dated",
            ContractType::PerpetualStyle => "perp-style",
            ContractType::Unknown => "unknown",
        }
    }
    pub fn parse(s: &str) -> ContractType {
        match s {
            "dated" => ContractType::Dated,
            "perp-style" => ContractType::PerpetualStyle,
            _ => ContractType::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstrumentKeyError {
    BadVenue,
    BadNativeId,
    MissingChainId,
    UnexpectedChainId,
    MissingContractType,
    UnexpectedContractType,
    Malformed,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstrumentKey {
    venue: String,
    market: MarketType,
    contract: Option<ContractType>,
    chain_id: Option<u64>,
    native_id: String,
}

fn valid_venue(v: &str) -> bool {
    !v.is_empty() && v.len() <= 32 && v.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn valid_native(n: &str) -> bool {
    !n.is_empty() && n.len() <= 128 && !n.contains(':') && !n.chars().any(|c| c.is_whitespace())
}

impl InstrumentKey {
    pub fn new(
        venue: &str,
        market: MarketType,
        contract: Option<ContractType>,
        chain_id: Option<u64>,
        native_id: &str,
    ) -> Result<InstrumentKey, InstrumentKeyError> {
        if !valid_venue(venue) {
            return Err(InstrumentKeyError::BadVenue);
        }
        if !valid_native(native_id) {
            return Err(InstrumentKeyError::BadNativeId);
        }
        match (market, contract) {
            (MarketType::Futures, None) => return Err(InstrumentKeyError::MissingContractType),
            (MarketType::Spot | MarketType::DexSwap, Some(_)) => return Err(InstrumentKeyError::UnexpectedContractType),
            _ => {}
        }
        match (market, chain_id) {
            (MarketType::DexSwap, None) => return Err(InstrumentKeyError::MissingChainId),
            (MarketType::Spot | MarketType::Futures, Some(_)) => return Err(InstrumentKeyError::UnexpectedChainId),
            _ => {}
        }
        // EVM addresses are case-insensitive: store lowercase so keys compare equal.
        let native = if market == MarketType::DexSwap { native_id.to_ascii_lowercase() } else { native_id.to_string() };
        Ok(InstrumentKey { venue: venue.to_string(), market, contract, chain_id, native_id: native })
    }

    pub fn spot(venue: &str, product_id: &str) -> Result<InstrumentKey, InstrumentKeyError> {
        Self::new(venue, MarketType::Spot, None, None, product_id)
    }

    pub fn venue(&self) -> &str { &self.venue }
    pub fn market(&self) -> MarketType { self.market }
    pub fn contract(&self) -> Option<ContractType> { self.contract }
    pub fn chain_id(&self) -> Option<u64> { self.chain_id }
    pub fn native_id(&self) -> &str { &self.native_id }

    pub fn parse(s: &str) -> Result<InstrumentKey, InstrumentKeyError> {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() < 3 {
            return Err(InstrumentKeyError::Malformed);
        }
        let market = MarketType::parse(parts[1]);
        match market {
            MarketType::Spot if parts.len() == 3 => Self::new(parts[0], market, None, None, parts[2]),
            MarketType::Futures if parts.len() == 4 => {
                Self::new(parts[0], market, Some(ContractType::parse(parts[2])), None, parts[3])
            }
            MarketType::DexSwap if parts.len() == 4 => {
                let chain = parts[2].parse::<u64>().map_err(|_| InstrumentKeyError::Malformed)?;
                Self::new(parts[0], market, None, Some(chain), parts[3])
            }
            _ => Err(InstrumentKeyError::Malformed),
        }
    }
}

impl fmt::Display for InstrumentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.venue, self.market.as_str())?;
        if let Some(c) = self.contract {
            write!(f, ":{}", c.as_str())?;
        }
        if let Some(ch) = self.chain_id {
            write!(f, ":{}", ch)?;
        }
        write!(f, ":{}", self.native_id)
    }
}
