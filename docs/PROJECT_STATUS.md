# Project status
- Updated: 2026-11-23
- Prompt pack: v2.0.0
- Current milestone: M2 — demo orders, recording, replay, backtest
- M1: accepted on the owner PC (installer rebuild + uninstall check still to do).
- M2 done and verified on the owner PC (S4): execution-engine (demo account, positions, TP/SL, split, background watch), chart-order-entry, orders-positions, risk-gateway, activity-log (+ journal files), stream-capture (trades + book, retention), replay, emergency-controls, order-presets.
- M2 left: indicators, strategy-schema, strategy-runtime, backtesting, dataset-catalog.
- Checks: Rust crates all pass + clippy, TS 40, i18n 392 keys × 3, no-float PASS, registry 14/14, UI smoke en/ru/es PASS.
- Next: strategy builder + backtest (rest of M2), then M3 scanner → Alerts, run manager, AI.
- Last report: docs/reports/2026-11-23-10.md
