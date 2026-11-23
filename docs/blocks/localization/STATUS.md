# Status: `localization`
- Stage: S4 Tested
- Flags: none
- Updated: 2026-11-22
- Evidence:
  - PROMPT.md v2.0.0 written 2026-11-19
  - S2: contract in src/blocks/localization/index.ts (t, setLocale, onLocaleChanged, formatDecimal, formatPercent, parseDecimalInput, formatDateTime, mapVenueError, pseudoCatalog)
  - S3: catalogs en-US/ru-RU/es-US, 83 keys incl. all 14 venue error codes and planned M1 screen strings
  - S4: node:test 9/9 (ru plurals 1/2/5/21/1.5, exact grouping, ambiguous input, pseudo-locale, error mapping, time zone); tools/check_i18n.ts PASS and mutation-tested (caught missing key, missing plural, placeholder drift)
- Open issues:
  - Screen-level clipping check with pseudo-locale happens when M1 screens exist (S6).
  - Assumptions 3, 4, 7 in docs/ASSUMPTIONS.md need owner confirmation.
- Next step: S5: wire into workspace-shell (locale picker on welcome screen and in Settings, persisted via settings)
- Docs checked: n/a (no external API)

## Decimal input rules (implemented in src/number.ts)
1. Spaces of any kind (incl. U+00A0, U+202F, U+2009) only as thousands separators, groups of 3.
2. Both '.' and ',' present: the last one is the decimal separator; the other must group by 3.
3. One separator repeated: grouping.
4. A single '.' or ',' with exactly 3 digits after a non-zero 1–3 digit integer part is ambiguous in every locale; the UI asks.
5. Otherwise a single '.' or ',' is the decimal separator in any locale.
