//! Latency and resource metrics with budgets from master §10.1.

use std::collections::BTreeMap;

/// Keeps the last `capacity` values of one metric and reports percentiles.
#[derive(Debug, Clone)]
pub struct Window {
    values: Vec<u64>,
    next: usize,
    capacity: usize,
    total_count: u64,
}

impl Window {
    pub fn new(capacity: usize) -> Window { Window { values: Vec::with_capacity(capacity), next: 0, capacity: capacity.max(1), total_count: 0 } }

    pub fn push(&mut self, v: u64) {
        if self.values.len() < self.capacity { self.values.push(v); } else { self.values[self.next] = v; }
        self.next = (self.next + 1) % self.capacity;
        self.total_count += 1;
    }

    /// Nearest-rank percentile (p in 1..=100). None when empty.
    pub fn percentile(&self, p: u32) -> Option<u64> {
        if self.values.is_empty() { return None; }
        let mut v = self.values.clone();
        v.sort_unstable();
        let rank = ((p.clamp(1, 100) as usize * v.len()).div_ceil(100)).max(1);
        Some(v[rank - 1])
    }

    pub fn len(&self) -> usize { self.values.len() }
    pub fn is_empty(&self) -> bool { self.values.is_empty() }
    pub fn total_count(&self) -> u64 { self.total_count }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetStatus { NoData, WithinBudget, OverBudget }

/// A budget: p-th percentile of a metric must stay at or below `limit`.
#[derive(Debug, Clone, Copy)]
pub struct Budget { pub percentile: u32, pub limit: u64, pub unit: &'static str }

/// Default budgets (master §10.1). Names are stable keys used by blocks that record metrics.
pub fn default_budgets() -> BTreeMap<&'static str, Budget> {
    BTreeMap::from([
        ("event_to_render_ms", Budget { percentile: 95, limit: 150, unit: "ms" }),
        ("cpu_percent", Budget { percentile: 50, limit: 15, unit: "%" }),
        ("memory_mb", Budget { percentile: 50, limit: 600, unit: "MB" }),
        ("cold_start_ms", Budget { percentile: 50, limit: 4_000, unit: "ms" }),
    ])
}

pub struct Metrics {
    windows: BTreeMap<String, Window>,
    budgets: BTreeMap<&'static str, Budget>,
    capacity: usize,
}

impl Default for Metrics {
    fn default() -> Self { Metrics { windows: BTreeMap::new(), budgets: default_budgets(), capacity: 2_000 } }
}

impl Metrics {
    pub fn record(&mut self, name: &str, value: u64) {
        let cap = self.capacity;
        self.windows.entry(name.to_string()).or_insert_with(|| Window::new(cap)).push(value);
    }

    pub fn window(&self, name: &str) -> Option<&Window> { self.windows.get(name) }

    pub fn budget_status(&self, name: &str) -> BudgetStatus {
        let (Some(b), Some(w)) = (self.budgets.get(name), self.windows.get(name)) else { return BudgetStatus::NoData };
        match w.percentile(b.percentile) {
            None => BudgetStatus::NoData,
            Some(v) if v <= b.limit => BudgetStatus::WithinBudget,
            Some(_) => BudgetStatus::OverBudget,
        }
    }

    /// Human-readable summary for the diagnostics export.
    pub fn summary(&self) -> String {
        let mut s = String::new();
        for (name, w) in &self.windows {
            let p = |q| w.percentile(q).map(|v| v.to_string()).unwrap_or_else(|| "-".into());
            let budget = match self.budgets.get(name.as_str()) {
                Some(b) => format!(" budget p{}≤{}{} → {:?}", b.percentile, b.limit, b.unit, self.budget_status(name)),
                None => String::new(),
            };
            s.push_str(&format!("{name}: n={} p50={} p95={} p99={} max={}{budget}\n", w.total_count(), p(50), p(95), p(99), p(100)));
        }
        s
    }
}
