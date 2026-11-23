# Changelog: `localization`
Newest first. Upgrade Requests go here before any change.

## 2026-11-22 — labels
- Owner decision: ru «ДЕМО ТРЕЙД» / «РЕАЛ ТРЕЙД»; en DEMO TRADING / LIVE TRADING; es OPERACIÓN DEMO / OPERACIÓN REAL.
- Added settings strings (8 keys × 3 locales).

## 2026-11-22 — S1 → S4
- Implemented i18n core, exact number formatting, locale decimal input with ambiguity detection, time zone display, venue error mapping, pseudo-locale.
- Catalogs: en-US, ru-RU, es-US (83 keys).
- CI: `tools/check_i18n.ts` (key parity, placeholders, plural forms, error codes, literal key usage).

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.
