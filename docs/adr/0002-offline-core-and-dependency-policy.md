# ADR 0002 — Offline-buildable core and dependency policy

- Status: Accepted
- Date: 2026-11-22
- Blocks: `domain-types`, `localization`, all future core blocks

## Context
Part of the work is done in a sandbox without package-registry access. Core logic must still be built and tested there. Third-party packages are also a supply-chain risk for a trading app.

## Decision
1. Core domain crates and TS modules (`domain-types`, `localization`, later `risk-gateway`, `execution-engine` logic, `indicators`, `strategy-schema` validation) are **std-only / no runtime dependencies** where reasonable.
2. Serialization (serde) for `domain-types` lives in a separate adapter crate `domain-types-serde`, built on a networked machine. Wire format: decimals as strings, timestamps as integer nanoseconds in strings, IDs as prefixed ULIDs.
3. The TypeScript mirror of `domain-types` is hand-written and kept identical to Rust by **shared test vectors** (`fixtures/domain-types/*.tsv`) run by both test suites. This replaces "generated from one schema" in the block DoD — pending owner approval (see domain-types CHANGELOG, Upgrade Request UR-1).
4. Every third-party dependency is pinned to an exact version and listed in `docs/DEPENDENCIES.md` with its licence and purpose.

## Consequences
- Core tests run anywhere with Rust + Node only.
- A few utilities (ULID, decimal) are our own code; they are covered by property tests and shared vectors.
