# Changelog: `storage-audit`
Newest first. Upgrade Requests go here before any change.

## 2026-11-22 — S1 → S2
- std-only crate: SHA-256, redaction, hash-chained append-only audit log (file + memory sinks), forward-only migration runner with checksums and backup.
- Audit log refuses to open on a broken chain, so tampered history is never written over.
- Plain 64-hex strings are not redacted (tx hashes); private keys are caught by field names.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.
