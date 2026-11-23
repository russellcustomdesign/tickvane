//! Clock health against venue server time (master §10.3).
//! Signed Coinbase requests use short-lived JWTs, so a wrong PC clock silently breaks private calls.

/// One round trip: local time when the request left, server time in the reply, local time when it arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockSample {
    pub local_send_ms: i64,
    pub server_ms: i64,
    pub local_recv_ms: i64,
}

impl ClockSample {
    /// server − local, assuming the server stamped the reply halfway through the round trip.
    pub fn offset_ms(&self) -> i64 { self.server_ms - (self.local_send_ms + self.local_recv_ms) / 2 }
    /// Half the round trip: the true offset is within ± this.
    pub fn uncertainty_ms(&self) -> i64 { (self.local_recv_ms - self.local_send_ms).max(0) / 2 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockStatus {
    /// No sample yet.
    Unknown,
    Ok,
    /// Show a warning (`status.clock_skew`); private calls still allowed.
    Warn,
    /// Block private (signed) requests until the clock is fixed.
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockHealth {
    pub status: ClockStatus,
    pub offset_ms: i64,
    pub uncertainty_ms: i64,
    pub samples: usize,
}

pub struct ClockMonitor {
    warn_ms: i64,
    block_ms: i64,
    interval_ms: i64,
    max_samples: usize,
    samples: Vec<ClockSample>,
    last_check_ms: Option<i64>,
}

impl Default for ClockMonitor {
    /// Thresholds from master §10.3: warn above 2 s, block above 30 s, re-check every 10 min.
    fn default() -> Self { ClockMonitor::new(2_000, 30_000, 600_000) }
}

impl ClockMonitor {
    pub fn new(warn_ms: i64, block_ms: i64, interval_ms: i64) -> ClockMonitor {
        ClockMonitor { warn_ms, block_ms, interval_ms, max_samples: 7, samples: vec![], last_check_ms: None }
    }

    /// Record a sample. Round trips longer than 10 s are ignored: too uncertain to judge the clock.
    pub fn record(&mut self, s: ClockSample) -> bool {
        if s.local_recv_ms < s.local_send_ms || s.uncertainty_ms() > 5_000 { return false; }
        self.samples.push(s);
        if self.samples.len() > self.max_samples { self.samples.remove(0); }
        self.last_check_ms = Some(s.local_recv_ms);
        true
    }

    pub fn should_check(&self, now_ms: i64) -> bool {
        match self.last_check_ms { None => true, Some(t) => now_ms - t >= self.interval_ms }
    }

    /// Median offset of recent samples (robust to one slow or odd reply).
    pub fn health(&self) -> ClockHealth {
        if self.samples.is_empty() {
            return ClockHealth { status: ClockStatus::Unknown, offset_ms: 0, uncertainty_ms: 0, samples: 0 };
        }
        let mut sorted: Vec<&ClockSample> = self.samples.iter().collect();
        sorted.sort_by_key(|s| s.offset_ms());
        let mid = sorted[sorted.len() / 2];
        let offset = mid.offset_ms();
        let unc = mid.uncertainty_ms();
        // Judge by the smallest skew consistent with the measurement, so a slow network never causes a false block.
        let least = (offset.abs() - unc).max(0);
        let status = if least > self.block_ms { ClockStatus::Block } else if least > self.warn_ms { ClockStatus::Warn } else { ClockStatus::Ok };
        ClockHealth { status, offset_ms: offset, uncertainty_ms: unc, samples: self.samples.len() }
    }

    /// Unknown counts as allowed: the venue itself will reject a bad signature, and we measure on first contact.
    pub fn private_calls_allowed(&self) -> bool { self.health().status != ClockStatus::Block }
}
