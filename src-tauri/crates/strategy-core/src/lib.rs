//! Blocks `strategy-schema`, `indicators`, `backtesting` (M2): the strategy format the builder and the AI write,
//! market features / indicators for its conditions, and backtests on recordings or venue candles.
pub mod backtest;
pub mod eval;
pub mod formula;
pub mod features;
pub mod indicators;
pub mod json;
pub mod patterns;
pub mod review;
pub mod live;
pub mod scan;
pub mod schema;
pub mod tick;

pub use backtest::{Backtest, Candle};
pub use live::{Action, LiveRun};
pub use schema::{Feature, Op, Strategy};
