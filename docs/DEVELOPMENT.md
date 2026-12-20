# Development

A Tauri 2 shell (`src-tauri/`) around a Svelte 5 interface (`src/`), on the
engine in `crates/core/`. Patched librespot crates are in `vendor/`
([VENDORING.md](VENDORING.md)).

## Build

```sh
npm ci
npm run app:build     # target/release/bundle/macos/Anacrusis.app
npm run app:install   # the same, then copy it to /Applications
```

`scripts/bundle.mjs` builds the interface without sample data, compiles
`anacrusis` in release, assembles the bundle from `tauri.conf.json` and signs it
ad hoc. `npm run app:build:tauri` does the same with the official Tauri bundler.
The first build downloads the Japanese dictionary.

## Checks

```sh
npm run check && npm test && npm run build
cargo test && cargo clippy --all-targets
```

Browser tests need Python with Playwright and a built interface:

```sh
python e2e/run.py smoke library lyrics journey
```

## Sample-data mode

```sh
npm run dev   # http://localhost:1420
```

No account, network or audio. URL parameters:
`view=home|search|liked|playlist|album|artist|queue|devices|lyrics|settings`,
`uri=<spotify uri>`, `t=<ms>`, `paused=1`, and
`scenario=default|signedOut|noClientId|offline|empty|loading|error|large|noLyrics|plainLyrics|lineLyrics|instrumental|cjk|longText`.
For example `http://localhost:1420/?view=lyrics&t=20000`.

The app itself never shows sample data: inside Tauri the real backend is always
chosen, and `app:build` leaves the sample backend out of the bundle.

## Live probes

These use the network and are skipped by default. What the word-level lyric
sources return for one track:

```sh
ANACRUSIS_PROBE_ARTIST="Artist" ANACRUSIS_PROBE_TITLE="Title" ANACRUSIS_PROBE_DURATION_MS=215000 \
  cargo test live_probe -- --ignored --nocapture
```

Add `ANACRUSIS_PROBE_SPOTIFY_ID=<22-character track id>` to probe Spicy Lyrics
too.

Real Canvas clips, using the stored login:

```sh
ANACRUSIS_CANVAS_IDS=<id>,<id> cargo test -p anacrusis canvas_probe -- --ignored --nocapture
```
