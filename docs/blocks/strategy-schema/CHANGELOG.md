# Changelog: `strategy-schema`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-23 — S1 → S3
- crate strategy-core: strategy format v1 (JSON, one file per strategy in %APPDATA%\Tickvane\strategies), 17 features in 4 groups, ops > < >= <= cross_up cross_down, all/any rules, size, TP/SL %, max positions, cooldown, local hours; parse errors name the field; round-trip test. UI: no-code builder + 4 templates (book imbalance, volume spike + breakout, RSI rebound, sell wall eaten).

## 2026-11-23 — indicator library (owner list)
- format v1.1 (additive): a side is a market measure or an indicator {f, tf, params, out}; compare with a number or with another measure/indicator (rhs); new ops rising/falling N bars, within_pct of a level; recent N bars; templates 1m+15m, 15m+1h, 1h+4h; builder: timeframe, output line, right side, help per indicator.
