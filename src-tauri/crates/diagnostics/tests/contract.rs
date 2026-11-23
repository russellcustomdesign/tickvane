use diagnostics::*;

fn sample(send: i64, server: i64, recv: i64) -> ClockSample { ClockSample { local_send_ms: send, server_ms: server, local_recv_ms: recv } }

#[test]
fn clock_offset_and_thresholds() {
    // PC clock 3 s behind the server, 100 ms round trip
    let s = sample(1_000_000, 1_003_050, 1_000_100);
    assert_eq!(s.offset_ms(), 3_000);
    assert_eq!(s.uncertainty_ms(), 50);

    let mut m = ClockMonitor::default();
    assert_eq!(m.health().status, ClockStatus::Unknown);
    assert!(m.private_calls_allowed(), "unknown does not block");
    m.record(sample(0, 500, 100));
    assert_eq!(m.health().status, ClockStatus::Ok);

    let mut warn = ClockMonitor::default();
    warn.record(s);
    assert_eq!(warn.health().status, ClockStatus::Warn);
    assert!(warn.private_calls_allowed());

    let mut block = ClockMonitor::default();
    block.record(sample(0, -45_000, 200)); // PC 45 s ahead
    assert_eq!(block.health().status, ClockStatus::Block);
    assert!(!block.private_calls_allowed());
}

#[test]
fn slow_network_never_causes_a_false_alarm() {
    let mut m = ClockMonitor::default();
    // 4.8 s round trip, server stamped late in the trip: apparent offset 2.3 s but within uncertainty
    m.record(sample(0, 4_700, 4_800));
    let h = m.health();
    assert_eq!(h.offset_ms, 2_300);
    assert_eq!(h.status, ClockStatus::Ok);
    // >10 s round trips are discarded
    assert!(!m.record(sample(0, 0, 11_000)));
    assert!(!m.record(sample(10, 0, 5)), "receive before send is invalid");
}

#[test]
fn median_ignores_one_odd_sample_and_interval_is_respected() {
    let mut m = ClockMonitor::default();
    for t in [0, 1, 2, 3] { m.record(sample(t * 1000, t * 1000 + 60, t * 1000 + 100)); }
    m.record(sample(5_000, 5_000 + 60_000, 5_100)); // one crazy reply
    assert_eq!(m.health().status, ClockStatus::Ok);
    assert!(!m.should_check(5_100 + 599_999));
    assert!(m.should_check(5_100 + 600_000));
    assert!(ClockMonitor::default().should_check(0));
}

#[test]
fn percentiles_and_budgets() {
    let mut w = Window::new(100);
    for v in 1..=100 { w.push(v); }
    assert_eq!((w.percentile(50), w.percentile(95), w.percentile(100)), (Some(50), Some(95), Some(100)));
    for v in 0..100 { w.push(1000 + v); } // window keeps only the last 100
    assert_eq!(w.percentile(1), Some(1000));
    assert_eq!(w.total_count(), 200);

    let mut m = Metrics::default();
    assert_eq!(m.budget_status("event_to_render_ms"), BudgetStatus::NoData);
    for _ in 0..96 { m.record("event_to_render_ms", 40); }
    for _ in 0..4 { m.record("event_to_render_ms", 900); }
    assert_eq!(m.budget_status("event_to_render_ms"), BudgetStatus::WithinBudget, "p95 = 40 ms");
    for _ in 0..10 { m.record("event_to_render_ms", 900); }
    assert_eq!(m.budget_status("event_to_render_ms"), BudgetStatus::OverBudget);
    assert!(m.summary().contains("event_to_render_ms: n=110"));
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ctt-diag-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn logs_rotate_keep_limit_and_redact() {
    let dir = tmp("rot");
    let log = RotatingLog::new(&dir, "app", 400, 2).unwrap();
    for i in 0..40 {
        log.write(i, Level::Info, "adapter-coinbase-public", &format!("message {i} api_key=SECRET{i}")).unwrap();
    }
    let files = log.files();
    assert_eq!(files.len(), 3, "current + 2 rotated: {files:?}");
    for f in &files {
        let t = std::fs::read_to_string(f).unwrap();
        assert!(t.len() <= 400 + 120);
        assert!(!t.contains("SECRET"), "secrets never reach disk");
    }
    let tail = log.tail(3);
    assert_eq!(tail.len(), 3);
    assert!(tail[2].contains("message 39"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn export_contains_sections_and_no_secrets() {
    let dir = tmp("exp");
    let log = RotatingLog::new(dir.join("logs"), "app", 10_000, 2).unwrap();
    log.write(1, Level::Error, "credentials", r#"failed with {"private_key":"-----BEGIN EC PRIVATE KEY-----abc-----END EC PRIVATE KEY-----"}"#).unwrap();
    log.write(2, Level::Warn, "net", "Authorization: Bearer eyJhbGciOiJFUzI1NiJ9.eyJzdWIiOiJ4In0.c2lnbmF0dXJlLXZhbHVl").unwrap();
    let mut clock = ClockMonitor::default();
    clock.record(sample(0, 3_050, 100));
    let mut metrics = Metrics::default();
    metrics.record("event_to_render_ms", 42);
    let p = export_diagnostics(dir.join("out"), 123, "0.1.0", &clock.health(), &metrics, &log).unwrap();
    let t = std::fs::read_to_string(p).unwrap();
    for section in ["## Clock", "status: Warn", "## Metrics", "event_to_render_ms", "## Recent log"] {
        assert!(t.contains(section), "missing {section}");
    }
    for secret in ["BEGIN EC PRIVATE KEY", "eyJhbGciOiJFUzI1NiJ9", "abc-----"] {
        assert!(!t.contains(secret), "leaked {secret}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
