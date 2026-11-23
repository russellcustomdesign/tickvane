# Changelog: `settings`
Newest first. Upgrade Requests go here before any change.

## 2026-11-22 — S1 → S4
- SettingsStore with namespaces, versions, migrations, corruption recovery, ordered writes, subscriptions, export.
- App namespace v1. Secrets are refused at registration (credentials block owns them).
- Bug found by test and fixed: a migrated file was not re-saved until the next change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- new ui settings: tabs, sizePresets, orderSize, orderType, hotkeys (validated).
