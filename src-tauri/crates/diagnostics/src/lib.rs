//! Block `diagnostics` — contract v1. See docs/blocks/diagnostics/PROMPT.md.

pub mod clock;
pub mod logs;
pub mod metrics;

pub use clock::{ClockHealth, ClockMonitor, ClockSample, ClockStatus};
pub use logs::{export_diagnostics, Level, RotatingLog};
pub use metrics::{default_budgets, Budget, BudgetStatus, Metrics, Window};

pub const CONTRACT_VERSION: u32 = 1;
