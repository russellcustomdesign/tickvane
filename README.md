# Tickvane

Crypto trading terminal (working title was "Crypto Trading Terminal").
"CMD"
Windows 11 desktop terminal for crypto trading (Coinbase Advanced, Kraken Pro), with chart trading, strategies, backtests and an AI assistant. Built block by block from `docs/MASTER_PROMPT.md`.

- Status of every block: `docs/blocks/registry.json` (also shown on the project canvas)
- Current state: `docs/PROJECT_STATUS.md`
- Session reports: `docs/reports/`

To launch the program:

Open the folder C:......\crypto-terminal.
In the address bar of this folder (at the top), type `cmd` and press Enter — a black window will appear.
In the black window, type the following command and press Enter:
`npm run app `
Wait 1–2 minutes. The program will open automatically.

To close it, close the program window and press Ctrl+C in the black window.
## Build and check (Windows 11)

Prerequisites, once:
1. Rust (stable, 1.80+) via https://rustup.rs — choose the MSVC toolchain.
2. Node.js 22 LTS.
3. Python 3.11+ (for repository checks).
4. Later milestones: WebView2 runtime (preinstalled on Windows 11) and Tauri prerequisites.

Commands, from the repository root:
```
npm install
npm run check
```
`npm install` downloads the pinned dev tools and creates package-lock.json (commit it; later use `npm ci`). `npm run check` runs: TypeScript typecheck, TS tests, translation check, no-float check, block registry validation, Rust tests and clippy.

Run parts separately:
```
npm test                      # TypeScript tests of all blocks
npm run check:i18n            # translation keys, plurals, placeholders
python tools/check_no_float.py
python tools/validate_registry.py .
cd src-tauri/crates && cargo test
```

## Run the app (Windows 11)
```
npm install          # once, and after updates that change package.json
npm run app          # development window with live public Coinbase data
npm run app:build    # Windows test installer (NSIS): src-tauri/target/release/bundle/nsis/Tickvane_0.1.0_x64-setup.exe
```
The first `npm run app` compiles the Rust side and downloads crates: 10–20 minutes. Later starts take seconds.
Keep the project outside OneDrive (e.g. `C:\Projects\crypto-terminal`): build folders are large.

## Repository layout
```
docs/                 master prompt, block prompts/status, ADRs, reports
src-tauri/            Tauri app (window, live feed)
src-tauri/crates/     Rust blocks (offline workspace, one crate per block)
src/app/              UI (React)
src/blocks/           TypeScript/UI blocks (one folder per block)
fixtures/             shared test vectors and recorded data
tools/                repository checks
```

## Test installer (preview, not for sale)
`npm run app:build` builds an unsigned NSIS installer. Windows SmartScreen will warn ("Windows protected your PC" → More info → Run anyway) because there is no code-signing certificate yet (master prompt §10.4, §10.10). The installed app is titled "Tickvane — Preview".

## UI checks
- `npm test` includes UI logic tests (`src/app/test`).
- `python tools/ui_smoke.py` renders the UI on mocked data in en/ru/es and checks for errors and clipped text (needs esbuild and Playwright with Chrome; used in the build sandbox).

## Поддержать автора / Support

Tickvane бесплатный. Если он вам полезен — можно отправить донат в биткоине.
Tickvane is free; a bitcoin donation to the author is appreciated.

**BTC:** `359jWmqmDySq2tbPKMuDpukVfbnHjTBoAP`

## Лицензия / License

См. файл [LICENSE](LICENSE). Программа бесплатная, но это не open-source: нельзя продавать её, выдавать за свою или убирать кнопку доната. Без гарантий; торговля криптовалютой связана с риском.

See [LICENSE](LICENSE). Free to use, but not open-source: no reselling, no passing it off as your own, and keep the donation button. No warranty; crypto trading is risky.
