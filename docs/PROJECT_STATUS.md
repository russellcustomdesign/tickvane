# Project status
- Updated: 2026-11-24
- Prompt pack: v2.0.0
- Current milestone: M2 — demo trading, recording, replay, strategies, backtest
- M1: accepted on the owner PC (installer rebuild + uninstall check still to do).
- M2 done and verified on the owner PC (S4): execution-engine (demo account, positions, TP/SL, split, background watch), chart-order-entry, orders-positions, risk-gateway, activity-log (+ journal files), stream-capture (trades + book, retention), replay, emergency-controls, order-presets; strategy builder + backtest + own indicators.
- Built since, waiting for the owner PC check: tick strategies (16 types, reports with entry reason, own loss limits), market analysis (live, all pairs), tick chart as the main chart with tick history at start, futures price step and book fixes, Alt + double click long / short, demo futures (shorts, leverage slider, margin, liquidation), «Очистить алерты».
- Checks: Rust crates all pass + clippy, TS 57, i18n 1466 keys × 3, registry 14/14, UI smoke en/ru/es PASS.
- Next (in order): 1) owner PC check of the above; 2) filters on market-analysis data → pair lists for strategies and Alerts; 3) M3 AI (provider, tools, chat; AI writes strategies); 4) installer rebuild; later funding payments on demo futures, M4 real trading with keys.
- Last report: docs/reports/2026-11-24-15.md
