# Dependencies

| Package | Version | Where | Licence | Purpose | Runtime? |
|---|---|---|---|---|---|
| typescript | 5.7.2 | dev | Apache-2.0 | typecheck | no |
| tsx | 4.23.12 | dev | MIT | run TS tests | no |
| @types/node | 22.10.2 | dev | MIT | Node types for tests/tools | no |

Core Rust crates (src-tauri/crates): none — std-only (ADR 0002).

App (first build on the owner PC; caret ranges until the first lockfile exists, then pinned from Cargo.lock / package-lock.json):
| Package | Range | Licence | Purpose |
|---|---|---|---|
| tauri / tauri-build | 2 | MIT/Apache-2.0 | desktop shell |
| tokio | 1 | MIT | async runtime |
| tokio-tungstenite (native-tls) | 0.26 | MIT | WebSocket client |
| futures-util | 0.3 | MIT/Apache-2.0 | stream/sink helpers |
| reqwest (native-tls) | 0.12 | MIT/Apache-2.0 | REST candles |
| react, react-dom | ^18.3.1 | MIT | UI |
| lightweight-charts | ^5.0.0 | Apache-2.0 (attribution required, ADR 0001) | charts |
| @tauri-apps/api, @tauri-apps/cli | ^2.0.0 | MIT/Apache-2.0 | IPC, build CLI |
| vite, @vitejs/plugin-react | ^6.0.0, ^4.3.4 | MIT | UI build |
| @types/react, @types/react-dom | ^18 | MIT | types |
Planned, not yet added: serde (domain-types-serde).

Note: the sandbox where some sessions run had TypeScript 6/7 and tsx 4.23 preinstalled and no registry access; the pinned versions above are what `npm ci` installs on the owner's machine.

## Commercial use (product is commercial, owner decision 2026-11-22)
All current dependencies use permissive licences (MIT, Apache-2.0) that allow closed-source commercial use.
Obligations: ship licence texts and Apache-2.0 NOTICE files in `THIRD_PARTY_NOTICES`; keep the TradingView attribution required by lightweight-charts.
Rule: no dependency with GPL/AGPL/SSPL or "non-commercial" terms may be added without owner approval.
