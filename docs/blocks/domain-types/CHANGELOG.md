# Changelog: `domain-types`
Newest first. Upgrade Requests go here before any change.

## 2026-11-22 — additive
- Added `market` module: Side, LevelUpdate, BookEvent, BookEventKind, TradeEvent, Candle. No breaking change.

## 2026-11-22 — S1 → S2
- Rust crate `domain-types` (std-only) and TS mirror implemented; shared vectors `fixtures/domain-types/decimal_vectors.tsv`.
- Tests: Rust 8/8, TS 6/6, clippy clean, no-float check added (`tools/check_no_float.py`).
- Stays at S2: serde golden fixtures and UR-1 pending.

### Upgrade Request UR-1 — APPROVED by owner 2026-11-22
- Goal: replace DoD item "Rust crate + generated TS package from one schema" with "TS mirror kept identical by shared test vectors run in both suites".
- Contract impact: none. Dependents: all TS blocks. Migration: none.
- Reason: no code generator without registry access; vectors give an executable equivalence check (ADR 0002).

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.
