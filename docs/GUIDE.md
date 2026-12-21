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
| Seek 5 s | `←` / `→` |
| Volume up / down | `+` / `-`, `↑` / `↓`, or `⌘↑` / `⌘↓` |
| Mute | `M` |
| Cycle shuffle / repeat | `S` / `R` |
| Like the playing song | `⇧L` |
| Add the playing song to a playlist | `A` |
| New playlist | `C` |
| Search | `/`, `⌘K` or `⌘F` |
| Quick jump to a playlist or screen | `⌘P` (again, or `Esc`, closes) |
| Liked Songs | `L` |
| Settings | `⌘,` |
| Queue / now playing panel | `Q` / `\` |
| Album / artist of the playing song | `V` / `⇧V` |
| Back / forward | `⌘[` / `⌘]` |
| Leave full screen lyrics, else go back | `Esc` |
| List of keys | `?` |
| Lyrics | `⌘L` |
| Romanize lyrics | `T` |
| Full screen lyrics (in the lyrics view) | `F` |
| Full screen window | `⇧F` or `⌃⌘F` |
| Play selected song | `Enter` |
| Song actions | right-click or `⇧F10` |
| On the selected song: add to playlist / queue | `A` / `Q` |
| On the selected song: like, album, artist | `⇧L`, `V`, `⇧V` |
| Remove the selected song from your playlist | `Delete` |
| Reorder in your playlist | drag, or `⌥↑` / `⌥↓` |
| Open playlist: pin / rename / delete | `⇧P` / `⇧R` / `⇧D` |
| Open album: save | `⇧S` |
| Lyrics view: seek 5 s | `←` / `→` |
| Lyrics view: browse lines | `↑` / `↓` |

The arrow keys seek and change the volume unless a list, slider or field has
focus, where they do their usual job. The keys spot-tui had
for following an artist (`⇧F`) and for a device list are not bound.

Single keys do nothing while you are typing in a field.

In the lyrics view, click a line to jump to it.

## Lyrics, queue and full screen

- Lyrics open inside the window, between the sidebars. **Full screen lyrics**
  (or `F`) hides everything else and fills the app window; the controls fade
  until the pointer moves.
- The button at the right end of the player bar puts the window itself in full
  screen (`⇧F`).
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

Anacrusis has two players:

- **Anacrusis** is built in (librespot). Ogg Vorbis at 320 kbps. Spotify's
  lossless tier is not available to it
  ([librespot#1580](https://github.com/librespot-org/librespot/issues/1580)).
- **Anacrusis Player** is Spotify's own background player, Soloist (set up under
  *Lossless player* below). With it, lossless FLAC works: a paired Soloist cached
  a 2:51 song as a 29 MB file, about 1.4 Mbit/s, where 320 kbps would be 7 MB.
  Spotify's community post says the quality is chosen in the Spotify app's
  Connect device menu; set Streaming quality to Lossless there.

When Soloist is set up and paired, songs you play in Anacrusis go to it. When it
is not, or Spotify refuses the request, they play in the built-in player.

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

## Lossless player

Settings > Lossless player sets up Spotify's
[Soloist](https://developer.spotify.com/documentation/soloist) as a second
device, **Anacrusis Player**. It needs Premium. It also covers a gap in the
built-in player: librespot can be refused a track's audio key
([librespot#1649](https://github.com/librespot-org/librespot/issues/1649)), and
then the song moves to Soloist.

1. **Download.** From Spotify's servers; Anacrusis checks Spotify's code signature.
2. **API key.** Your own, from
   <https://developer.spotify.com/dashboard/soloist>. Soloist stores it.
3. **Pair once.** Start it, open a Spotify app on the same network (on this Mac,
   Spotify needs Local Network access in System Settings > Privacy & Security),
   and pick Anacrusis Player. Then choose Lossless in that app's Settings >
   Audio quality.

After that Anacrusis starts Soloist when it opens (about 80 MB of memory) and
plays through it. **Play through it by default** turns that off. Mixes and other
playlists Spotify makes are sent to it too; if Spotify refuses one, it plays in
the built-in player and says so.

What changes on Soloist: volume levelling does not apply, and lyrics follow the
Web API's position, which is less precise than the built-in player's. Builds
expire about 90 days after they are made; **Update** fetches the current one,
and until then songs play in the built-in player. Signing out does not remove
it; **Remove lossless player** does.

## Logs

```sh
tail -f ~/Library/Logs/anacrusis/anacrusis.log
```

The log rotates to `anacrusis.log.old` at launch once it passes 5 MB. To watch
terminal output (including the sign-in links), run `/Applications/Anacrusis.app/Contents/MacOS/anacrusis`.
