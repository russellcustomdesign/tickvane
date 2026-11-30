# Venue capability matrix

Generated from venue manifests (`src-tauri/crates/venue-registry`). Do not edit by hand.

Evidence: Documented = read in official docs, not yet exercised by our adapter; Tested = adapter contract tests; LiveVerified = checked on the real venue with owner approval.

| Venue | State | Market | Public data | Private data | Order types | Flags | Auth | Requirements | Evidence |
|---|---|---|---|---|---|---|---|---|---|
| Coinbase Advanced | Planned | spot | Products, Candles, Trades, Level2, Ticker, Heartbeats, Status | UserOrders | Market, Limit, StopLimit, Bracket | PostOnly | CdpJwt | — | Documented |
| Coinbase Advanced | Planned | futures (dated) | Products, Candles, Trades, Level2, Ticker, Heartbeats, Status | UserOrders | Market, Limit, StopLimit, Bracket | PostOnly, ClosePosition | CdpJwt | CfmEligibility | Documented |
| Coinbase Advanced | Planned | futures (perp-style) | Products, Candles, Trades, Level2, Ticker, Heartbeats, Status | UserOrders | Market, Limit, StopLimit, Bracket | PostOnly, ClosePosition | CdpJwt | CfmEligibility | Documented |
| Kraken Pro | Planned | spot | Products, Candles, Trades, Level2, Ticker, Heartbeats, Status | UserOrders | Market, Limit | PostOnly | ApiKey | — | Documented |
| Uniswap | Planned | dex-swap | PoolLiquidity, SwapHistory | Quotes | Swap | — | WalletSignature | RegionEligibility | Documented |

## Sources
- Coinbase Advanced (docs checked: not yet)
  - REST API: https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/rest-api
  - WebSocket channels: https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/websocket/websocket-channels
  - Sandbox: https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/sandbox
- Kraken Pro (docs checked: not yet)
  - WebSocket v2: https://docs.kraken.com/exchange/api-reference/spot-websocket
  - REST market data: https://docs.kraken.com/exchange/guides/general/historical-data
- Uniswap (docs checked: not yet)
  - Swapping API integration guide: https://developers.uniswap.org/docs/trading/swapping-api/integration-guide
  - API docs: https://api-docs.uniswap.org/
