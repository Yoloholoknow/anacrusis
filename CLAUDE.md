# Anacrusis

macOS Spotify client: Tauri 2 + Svelte 5 UI over a Rust engine.

## Commands
- UI: `npm ci`, `npm run dev` (sample data), `npm run check`, `npm test`, `npm run build`
- App: `npm run app:build` (target/release/bundle/macos/Anacrusis.app)
- Rust: `cargo test` (needs `dist/`), `cargo clippy --all-targets`, `cargo fmt`; first build downloads IPADIC
- Browser suites: `npm run build && python e2e/run.py smoke library lyrics journey` (Playwright)

## Layout
- `src/` UI; `src/lib/backend/` is the contract and the real and sample backends
- `src-tauri/` crate `anacrusis`: commands and engine
- `crates/core/` crate `anacrusis-core`: sign-in, Web API, playback, lyrics
- `vendor/` patched librespot crates

## Conventions
- A command is added in `contract.rs`, `commands.rs`, `lib.rs`, `types.ts`, `tauri.ts`, `mock.ts` and `fixtures/contract/commands.json`
- `[patch.crates-io]` in Cargo.toml must survive `cargo add/remove`; see docs/VENDORING.md
- `engine/push.rs`: Connect updates trigger the Web API look at other devices; keep the timer slow, Spotify's quota is small
- `engine/internal.rs` holds everything read through librespot's unofficial endpoints
- `migrate.rs` copies settings and logins from spot-tui's folders once
