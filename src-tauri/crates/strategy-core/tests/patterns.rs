use strategy_core::patterns::{atr, detect, pivots, summarize, Bar, KINDS, STRONG};

/// Bars along straight segments between waypoints (each segment `step` bars), high / low ± 0.3, 15-minute bars.
fn path(points: &[f64], step: usize) -> Vec<Bar> {
    let mut v = vec![];
    for w in points.windows(2) {
        for k in 0..step {
            let c = w[0] + (w[1] - w[0]) * k as f64 / step as f64;
            v.push(c);
        }
    }
    v.push(*points.last().unwrap());
    v.iter().enumerate().map(|(i, &c)| Bar { t: 1_795_000_000 + i as i64 * 900, o: c, h: c + 0.3, l: c - 0.3, c, v: 10.0 }).collect()
}

#[test]
fn pivots_and_atr() {
    let b = path(&[100.0, 110.0, 100.0, 110.0], 10);
    let (hi, lo) = pivots(&b, 3);
    assert_eq!(hi, vec![10], "the last bar has no right side yet");
    assert_eq!(lo, vec![20]);
    assert!(atr(&b, 14) > 0.9 && atr(&b, 14) < 1.7);
}

#[test]
fn support_and_resistance_from_repeated_turns() {
    let b = path(&[105.0, 100.0, 110.0, 100.0, 110.0, 100.0, 110.0, 104.0], 8);
    let p = detect(&b, 900, &["sr"]);
    let sup = p.iter().find(|x| x.name == "support").expect("support");
    let res = p.iter().find(|x| x.name == "resistance").expect("resistance");
    assert!((sup.lines[0].p1 - 99.7).abs() < 0.2, "{}", sup.lines[0].p1);
    assert!((res.lines[0].p1 - 110.3).abs() < 0.2);
    assert!(sup.why[0].starts_with("touches|n=3"), "{:?}", sup.why);
    assert_eq!(sup.bias, 1); assert_eq!(res.bias, -1);
    assert!(sup.dist < 0.0 && res.dist > 0.0);
}

#[test]
fn double_bottom_with_neck_and_target() {
    let b = path(&[110.0, 100.0, 108.0, 100.1, 104.0], 9);
    let p = detect(&b, 900, &["double"]);
    let d = p.iter().find(|x| x.name == "double_bottom").expect("double bottom");
    assert_eq!(d.status, "forming");
    let neck = d.lines.iter().find(|l| l.role == "neck").unwrap().p1;
    assert!((neck - 108.3).abs() < 0.01, "{neck}");
    assert!((d.target.unwrap() - (108.3 + (108.3 - 99.7))).abs() < 0.3);
    // a close above the neck confirms it
    let b2 = path(&[110.0, 100.0, 108.0, 100.1, 112.0], 9);
    let d2 = detect(&b2, 900, &["double"]).into_iter().find(|x| x.name == "double_bottom").unwrap();
    assert_eq!(d2.status, "ready");
}

#[test]
fn range_and_its_breakout() {
    let mut pts = vec![90.0, 100.0];
    for _ in 0..9 { pts.push(100.6); pts.push(100.0); }
    let b = path(&pts, 2);
    let mut long = path(&[80.0, 90.0], 20);
    let off = long.len() as i64;
    long.extend(b.into_iter().map(|x| Bar { t: x.t + off * 900, ..x }));
    let r = detect(&long, 900, &["hs"]).into_iter().find(|x| x.name == "range").expect("range");
    assert_eq!(r.status, "forming");
    assert!(r.why[0].starts_with("range|bars=24"));
}

#[test]
fn symmetric_triangle() {
    let b = path(&[100.0, 120.0, 103.0, 118.0, 106.0, 116.0, 108.0, 114.0, 111.5], 6);
    let p = detect(&b, 900, &["triangle"]);
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].name, "triangle_sym");
    assert_eq!(p[0].lines.len(), 2);
    assert!(p[0].lines[0].p2 > p[0].lines[1].p2, "top above bottom at now");
}

#[test]
fn volume_poc_where_the_volume_was() {
    let mut b = path(&[100.0, 110.0, 100.0, 110.0, 100.0], 10);
    for x in b.iter_mut() { if (x.c - 104.0).abs() < 0.6 { x.v = 500.0; } }
    let p = detect(&b, 900, &["volume"]);
    let poc = p.iter().find(|x| x.name == "poc").unwrap();
    assert!((poc.lines[0].p1 - 104.0).abs() < 0.8, "{}", poc.lines[0].p1);
    assert!(p.iter().any(|x| x.name == "vah") && p.iter().any(|x| x.name == "val") && p.iter().any(|x| x.name == "vwap"));
}

#[test]
fn every_kind_runs_and_serializes() {
    let b = path(&[100.0, 120.0, 95.0, 118.0, 97.0, 115.0, 99.0, 113.0, 104.0, 125.0, 110.0], 7);
    let all = detect(&b, 900, &KINDS);
    assert!(all.len() >= 8, "{}", all.len());
    for p in &all {
        let j = p.to_json();
        assert!(strategy_core::json::parse(&j).is_ok(), "{j}");
        assert!(KINDS.contains(&p.kind));
        assert!(!p.why.is_empty());
        assert!(p.score <= 100);
    }
    assert!(detect(&b[..20], 900, &KINDS).is_empty(), "too few bars");
}

#[test]
fn inverse_head_and_shoulders_and_falling_wedge() {
    let b = path(&[112.0, 100.0, 106.0, 94.0, 106.2, 100.4, 104.0], 7);
    let h = detect(&b, 900, &["hs"]).into_iter().find(|x| x.name == "hs_inverse").expect("inverse h&s");
    assert_eq!(h.bias, 1);
    assert_eq!(h.status, "forming");
    assert!(h.target.unwrap() > 112.0, "{:?}", h.target);
    let w = path(&[130.0, 110.0, 124.0, 106.0, 119.0, 103.5, 114.0, 102.0, 108.0], 6);
    let p = detect(&w, 900, &["hs"]);
    assert!(p.iter().any(|x| x.name == "wedge_down" && x.bias == 1), "{:?}", p.iter().map(|x| x.name).collect::<Vec<_>>());
}

#[test]
fn zones_merge_across_timeframes_and_give_filter_numbers() {
    let a = path(&[105.0, 100.0, 110.0, 100.0, 110.0, 100.0, 110.0, 104.0], 8);
    // the same picture on a second timeframe: its support / resistance land on the same prices
    let b: Vec<Bar> = a.iter().map(|x| Bar { t: x.t * 4, ..*x }).collect();
    let s = summarize(&[(900, &a), (3600, &b)], 1);
    assert!(!s.zones.is_empty());
    assert!(s.zones.windows(2).all(|w| w[0].lo <= w[1].lo), "sorted by price");
    assert!(s.zones.iter().all(|z| (z.hi - z.lo) / z.lo < 0.03), "no chains: {:?}", s.zones);
    let sup = s.zones.iter().find(|z| z.lo < 100.0 && z.hi > 99.5).expect("support zone");
    assert!(sup.n >= 2 && sup.tfs == 3, "{sup:?}");
    assert!(sup.score >= STRONG);
    let (d, sc) = s.nearest(104.0, true).expect("support below");
    assert!(d < 1.5, "{d}");
    assert!(sc >= STRONG);
    let (u, _) = s.nearest(104.0, false).expect("resistance above");
    assert!(u < 3.0, "{u}");
    assert_eq!(s.inside(100.0), sup.score.max(s.inside(100.0)));
    assert!(s.near_count(104.0, 3.0) <= s.zones.len());
}
