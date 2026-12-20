# Guide

Building and first run are in the [README](../README.md). Working on the code is
in [DEVELOPMENT.md](DEVELOPMENT.md).

**Gatekeeper.** An app you built yourself opens normally. It is not notarized, so
a copy that was downloaded or AirDropped is blocked; open System Settings >
Privacy & Security and choose **Open Anyway**, or run
`xattr -dr com.apple.quarantine /Applications/Anacrusis.app`.

## Setup and sign-in

The app shows what is missing. It asks for the **client ID** of your developer
app (a public identifier, not the client secret) and saves it. Settings has the
same field, plus one for the optional Spicy Lyrics key. Changing the client ID
signs you out. Sign-in takes two browser approvals (playback,
then library). Their callbacks use ports 8898 and 8888, so quit any other
sign-in first. Sign-in gives up after 5 minutes.

- A Finder-launched app does not see shell variables, so
  `ANACRUSIS_CLIENT_ID` and `SPICY_LYRICS_API_KEY` must be in `config.toml`.
- Settings, pins and logins are in `~/Library/Application Support/anacrusis/`
  and `~/Library/Caches/anacrusis/`.

**Coming from spot-tui.** Anacrusis used to share its folders. On first launch it
copies `config.toml`, the app settings, pins and both logins across and leaves
the originals. The two apps are separate from then on. If one of them later asks
you to sign in again, that is the other having renewed the shared library login.

## Shortcuts

| Action | Keys |
|--------|------|
| Play or pause | `Space` |
| Next / previous song | `N` / `P`, or `⌘→` / `⌘←` |
| Volume up / down | `+` / `-`, or `⌘↑` / `⌘↓` |
| Mute | `M` |
| Cycle shuffle / repeat | `S` / `R` |
| Search | `/`, `⌘K` or `⌘F` |
| Settings | `⌘,` |
| Queue / now playing panel | `Q` / `\` |
| Album / artist of the playing song | `V` / `⇧V` |
| Back / forward | `⌘[` / `⌘]` |
| Leave full screen lyrics, else go back | `Esc` |
| List of keys | `?` |
| Lyrics | `⌘L` |
| Romanize lyrics | `T` |
| Full screen lyrics (in the lyrics view) | `F` |
| Full screen window | `⌃⌘F` |
| Play selected song | `Enter` |
| Song actions | right-click or `⇧F10` |
| Reorder in your playlist | drag, or `⌥↑` / `⌥↓` |
| Lyrics view: seek 5 s | `←` / `→` |
| Lyrics view: browse lines | `↑` / `↓` |

Single keys do nothing while you are typing in a field.

In the lyrics view, click a line to jump to it.

## Lyrics, queue and full screen

- Lyrics open inside the window, between the sidebars. **Full screen lyrics**
  (or `F`) hides everything else and fills the display; the controls fade until
  the pointer moves.
- The button at the right end of the player bar puts the window itself in full
  screen.
- Behind the words, the cover's colours drift. Songs with a Spotify Canvas play
  it there instead; the **Canvas** button turns that off.
- The queue is a tab of the right-hand panel. In narrow windows it slides over
  the page.

## Configuration

`~/Library/Application Support/anacrusis/config.toml`. It can hold a secret key,
so keep it private (`chmod 600`). The client ID and Spicy Lyrics key can be
entered in the app, which writes this file and makes it owner-only. The other
keys are edited by hand.

| Key | Default | Meaning |
|-----|---------|---------|
| `spotify_client_id` | required | Client ID of your Spotify developer app. `ANACRUSIS_CLIENT_ID` overrides it. |
| `spicy_lyrics_key` | none | Spicy Lyrics developer key (`sl_sk_...`). `SPICY_LYRICS_API_KEY` overrides it. |
| `romanize_lyrics` | `false` | Start with romanized lyrics. |
| `media_controls` | `true` | Now Playing and media keys. |

## Lyric sources

Word-timed sheets win over line-timed ones. In order:

| Source | Matched by | Notes |
|--------|-----------|-------|
| Spicy Lyrics | track id | needs a key; passes on some Apple Music sheets |
| Unison (Better Lyrics) | track id, ISRC | community syncs |
| AMLL TTML DB | track id | community syncs, mostly Chinese and Japanese |
| NetEase, Kugou | title, artist, duration within 2 s | unofficial APIs |
| lrclib | title, artist, album, duration | also plain and instrumental |
| Spotify, YouTube Music | track id / search | line-timed |

There is no direct Apple Music source: its lyrics need a paid subscriber's
token and Apple has no public API for them.

### Sync

The engine subtracts the audio still queued in librespot's backend (about
0.6 s) from the reported position. The **Sync** control is for what is left: a
Bluetooth output's own delay, and sheets that were timed badly. It is
remembered per song.

## Audio quality

The stream is Ogg Vorbis at 320 kbps. Spotify's lossless tier is not available
to librespot
([librespot#1580](https://github.com/librespot-org/librespot/issues/1580)), so
librespot cannot play it. Two routes may, both outside Anacrusis's own player:

- The official Spotify app, with lossless turned on in its settings. Pick it in
  Devices and control it from here.
- Soloist (the backup player below). Spotify's [launch
  post](https://community.spotify.com/t5/Spotify-for-Developers/Spotify-Soloist-a-new-terminal-based-player-for-headless-and-DIY/td-p/7529090)
  says lossless works; users there report having to choose it in another Spotify
  app's device menu, and some never saw it take effect. Not yet confirmed here.

**Volume levelling** (Settings > Playback, off by default) turns loud songs down
so they match quiet ones. It takes effect at once.

## Mixes and artist top songs

A developer-mode app's Web API will not list the songs of playlists Spotify
makes (editorial ones, Daily Mix, Discover Weekly), and no longer gives an
artist's top songs. Both are read over the librespot session instead
(`src-tauri/src/engine/internal.rs`). This is unofficial and can break without
notice; artist pages then fall back to a search.

No API lists your mixes, so Home's **Mixes** shelf collects them: any played on
this device or seen playing on another while Anacrusis is open, any in your
recently played, and any saved to your library.

## Backup player

**Optional, and only partly tested:** downloading, saving a key and starting it
work; pairing and the hand-off after a failed song have not been tried. Nothing
depends on it: without it, a song librespot is refused just fails.

librespot can be refused a track's audio key
([librespot#1649](https://github.com/librespot-org/librespot/issues/1649)).
Settings > Backup player sets up Spotify's
[Soloist](https://developer.spotify.com/documentation/soloist) as a second
device, **Anacrusis Player**:

1. **Download.** From Spotify's servers; Anacrusis checks Spotify's code signature.
2. **API key.** Your own, from
   <https://developer.spotify.com/dashboard/soloist> (needs Premium). Soloist
   stores it.
3. **Pair once.** Start it and pick Anacrusis Player in a Spotify app on the same
   network.

When a track fails in Anacrusis, playback moves to Anacrusis Player. It runs only after it
has been needed or started by hand. Lyrics there follow the Web API's position,
which is less precise. Builds expire 90 days after they are made; **Update**
fetches the current one. Signing out removes it.

## Logs

```sh
tail -f ~/Library/Logs/anacrusis/anacrusis.log
```

The log rotates to `anacrusis.log.old` at launch once it passes 5 MB. To watch
terminal output (including the sign-in links), run `/Applications/Anacrusis.app/Contents/MacOS/anacrusis`.
