//! MVP venue manifests. Both stay `Planned` until their adapters reach S4 (master §3).
//! Capabilities are `Documented` (from official docs) until adapter contract tests exercise them.

use crate::*;
use std::collections::BTreeSet;

fn set<T: Ord + Copy>(xs: &[T]) -> BTreeSet<T> { xs.iter().copied().collect() }

pub fn coinbase() -> VenueManifest {
    use DataChannel::*;
    let futures = |contract| MarketCapabilities {
        market: MarketType::Futures,
        contract: Some(contract),
        public_data: set(&[Products, Candles, Trades, Level2, Ticker, Heartbeats, Status]),
        private_data: set(&[UserOrders]),
        order_types: set(&[OrderType::Market, OrderType::Limit, OrderType::StopLimit, OrderType::Bracket]),
        flags: set(&[OrderFlag::PostOnly, OrderFlag::ClosePosition]),
        trading_auth: Some(Auth::CdpJwt),
        requirements: set(&[Requirement::CfmEligibility]),
        evidence: Evidence::Documented,
    };
    VenueManifest {
        id: "coinbase",
        display_name: "Coinbase Advanced",
        kind: VenueKind::Cex,
        state: VenueState::Planned,
        regions: vec!["US"],
        chain_ids: vec![],
        markets: vec![
            MarketCapabilities {
                market: MarketType::Spot,
                contract: None,
                public_data: set(&[Products, Candles, Trades, Level2, Ticker, Heartbeats, Status]),
                private_data: set(&[UserOrders]),
                order_types: set(&[OrderType::Market, OrderType::Limit, OrderType::StopLimit, OrderType::Bracket]),
                flags: set(&[OrderFlag::PostOnly]),
                trading_auth: Some(Auth::CdpJwt),
                requirements: set(&[]),
                evidence: Evidence::Documented,
            },
            futures(ContractType::Dated),
            futures(ContractType::PerpetualStyle),
        ],
        docs: vec![
            ("REST API", "https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/rest-api"),
            ("WebSocket channels", "https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/websocket/websocket-channels"),
            ("Sandbox", "https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/sandbox"),
        ],
        docs_checked: None,
    }
}

/// Kraken Pro (owner 2026-11-30: the second venue module): spot for now — public data by WebSocket v2 and REST.
pub fn kraken() -> VenueManifest {
    use DataChannel::*;
    VenueManifest {
        id: "kraken",
        display_name: "Kraken Pro",
        kind: VenueKind::Cex,
        state: VenueState::Planned,
        regions: vec!["US"],
        chain_ids: vec![],
        markets: vec![MarketCapabilities {
            market: MarketType::Spot,
            contract: None,
            public_data: set(&[Products, Candles, Trades, Level2, Ticker, Heartbeats, Status]),
            private_data: set(&[UserOrders]),
            order_types: set(&[OrderType::Market, OrderType::Limit]),
            flags: set(&[OrderFlag::PostOnly]),
            trading_auth: Some(Auth::ApiKey),
            requirements: set(&[]),
            evidence: Evidence::Documented,
        }],
        docs: vec![
            ("WebSocket v2", "https://docs.kraken.com/exchange/api-reference/spot-websocket"),
            ("REST market data", "https://docs.kraken.com/exchange/guides/general/historical-data"),
        ],
        docs_checked: None,
    }
}

pub fn uniswap() -> VenueManifest {
    use DataChannel::*;
    VenueManifest {
        id: "uniswap",
        display_name: "Uniswap",
        kind: VenueKind::Dex,
        state: VenueState::Planned,
        regions: vec!["US"],
        chain_ids: vec![1],
        markets: vec![MarketCapabilities {
            market: MarketType::DexSwap,
            contract: None,
            // Quotes need the Trading API key; pool data and history come from RPC/indexer.
            public_data: set(&[PoolLiquidity, SwapHistory]),
            private_data: set(&[Quotes]),
            order_types: set(&[OrderType::Swap]),
            flags: set(&[]),
            trading_auth: Some(Auth::WalletSignature),
            requirements: set(&[Requirement::RegionEligibility]),
            evidence: Evidence::Documented,
        }],
        docs: vec![
            ("Swapping API integration guide", "https://developers.uniswap.org/docs/trading/swapping-api/integration-guide"),
            ("API docs", "https://api-docs.uniswap.org/"),
        ],
        docs_checked: None,
    }
}

/// Registry with the MVP venues, as the app starts.
pub fn default_registry() -> Registry {
    let mut r = Registry::new();
    r.register(coinbase(), None).expect("coinbase manifest valid");
    r.register(kraken(), None).expect("kraken manifest valid");
    r.register(uniswap(), None).expect("uniswap manifest valid");
    r
}
