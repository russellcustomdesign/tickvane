# Status: `ai-provider`
- Stage: S3 Implemented
- Flags: none
- Updated: 2026-11-24
- Evidence:
  - 2026-11-24: crate ai-core (Anthropic + OpenAI-compatible request / reply, error codes, daily spend limit; tests/ai.rs 6) + app ai.rs (key in Windows Credential Manager, settings, usage)
  - PROMPT.md v2.0.0 written 2026-11-19
- Open issues:
  - Real calls to the chosen service not verified on the owner PC
- Next step: Owner PC: build (keyring), key, first tasks; then S4 with the owner's checks
