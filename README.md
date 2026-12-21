# Anacrusis

A small Spotify client for macOS, built around lyrics. It plays audio itself and
appears in Spotify's device list as **Anacrusis**. The name is Anacrusis: the
notes sung before the first beat.

![Word-by-word lyrics in full screen](docs/screenshots/lyrics.jpg)

![Home, with the library sidebar and now playing panel](docs/screenshots/home.jpg)

<sub>Screenshots use invented sample data.</sub>

**Unofficial.** Anacrusis is not affiliated with or endorsed by Spotify. It plays
audio through [librespot](https://github.com/librespot-org/librespot), a
reverse-engineered client library, and Spotify's terms may not allow that. Use it
at your own risk. Spotify Premium is required.

## What it does

- **Lyrics.** Word-by-word where a source has them: Spicy Lyrics (with your own
  key), Unison, AMLL TTML DB, NetEase and Kugou, then line by line from LRCLIB,
  Spotify and YouTube Music. Japanese, Chinese and Korean can be romanized.
- **Full screen lyrics** over the song's Canvas clip or its cover's colours.
- **The rest of a player.** Library, playlists, Spotify's mixes, search, queue,
  devices, media keys and keyboard shortcuts.
- **Audio.** Ogg Vorbis at 320 kbps from the built-in player, with optional
  volume levelling. For lossless, set up Spotify's own Soloist player in
  Settings and Anacrusis plays through it.

## Install

Anacrusis needs an Apple Silicon Mac (macOS 14 or newer).

**From a disk image.** Open `Anacrusis_<version>_aarch64.dmg` and drag Anacrusis
onto Applications. The app is signed ad hoc, not notarized by Apple, so macOS
blocks the first launch of a downloaded copy: right-click it, choose Open, then
Open again. If that is refused, run
`xattr -dr com.apple.quarantine /Applications/Anacrusis.app` once.

**From source.** You also need Xcode Command Line Tools, Rust 1.88+ and Node 22.12+.

```sh
git clone https://github.com/Yoloholoknow/anacrusis.git
cd anacrusis
npm ci
npm run app:install   # builds, signs locally, copies to /Applications
npm run app:dmg       # or: builds the disk image instead
```

The disk image lands in `target/release/bundle/dmg/`. An app you build yourself
is never quarantined, so it opens without the steps above.

## First run

Anacrusis uses **your own** free Spotify developer app, so there is no shared key
in this repository.

1. Create an app at <https://developer.spotify.com/dashboard>.
2. Add the redirect URI `http://127.0.0.1:8888/callback`.
3. Open Anacrusis, paste the app's **Client ID** (not the secret), and sign in.

Everything else is in the [guide](docs/GUIDE.md): shortcuts, configuration, lyric
sources, audio quality and the optional lossless player.

## Privacy

Anacrusis has no server and no analytics. It talks to Spotify, and to the lyric
sources above, which receive the song being looked up (its Spotify ID, ISRC or
title and artist). Logins and keys stay on your Mac, in files only your account
can read; they are not encrypted.

## Development

`npm run dev` runs the interface in a browser on sample data, with no account
needed. See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). Possible additions are in
the [roadmap](docs/ROADMAP.md).

## Credits and licence

Built on [librespot](https://github.com/librespot-org/librespot), Tauri and
Svelte, and grown out of the terminal client
[spot-tui](https://github.com/Yoloholoknow/spot-tui). Lyrics belong to their
owners and come from the services named above.

`MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
The vendored librespot crates stay MIT
([vendor/LICENSE-librespot-MIT](vendor/LICENSE-librespot-MIT), see
[docs/VENDORING.md](docs/VENDORING.md)).
