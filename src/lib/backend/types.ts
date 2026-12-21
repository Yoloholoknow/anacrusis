// The contract between the web UI and the Rust engine. Mirrored by
// src-tauri/src/contract.rs; fixtures/contract/*.json is checked by both sides.
// Changing anything here means changing types.ts, schema.ts, contract.rs and the
// fixture together. Additive edits only.
//
// Rust is the only writer of playback and library state; the UI is a view.
// Times: fields ending in Ms are milliseconds, lyric start/end are seconds.

/** A Spotify URI, e.g. "spotify:track:…". */
export type Uri = string;

/** Context URI for Liked Songs; the engine maps it to the account's collection. */
export const LIKED_CONTEXT: Uri = 'spotify:collection:tracks';

export type ViewName =
  | 'home' | 'search' | 'liked' | 'playlist' | 'album' | 'artist'
  | 'queue' | 'devices' | 'lyrics' | 'settings';

export interface ArtistRef { uri: Uri; name: string }
export interface AlbumRef { uri: Uri; name: string }

export interface Track {
  uri: Uri;
  title: string;
  artists: ArtistRef[];
  album: AlbumRef;
  /** 0 when unknown. */
  durationMs: number;
  coverUrl: string | null;
  explicit: boolean;
  playable: boolean;
  /** null when not (yet) known. */
  liked: boolean | null;
  /** RFC 3339, for liked songs and playlist entries. */
  addedAt: string | null;
}

export interface Album {
  uri: Uri;
  name: string;
  artists: ArtistRef[];
  coverUrl: string | null;
  year: number | null;
  trackCount: number | null;
  saved: boolean | null;
}

export interface Artist {
  uri: Uri;
  name: string;
  coverUrl: string | null;
  followed: boolean | null;
}

export interface Playlist {
  uri: Uri;
  name: string;
  description: string;
  owner: string;
  trackCount: number;
  coverUrl: string | null;
  /** The signed-in user may rename it and change its tracks. */
  editable: boolean;
  /** In the user's library. */
  followed: boolean;
  /** Local pin (never synced with Spotify). */
  pinned: boolean;
}

export interface Page<T> { items: T[]; offset: number; limit: number; total: number }

export interface HomeData {
  recentlyPlayed: Track[];
  topTracks: Track[];
  topArtists: Artist[];
  playlists: Playlist[];
  albums: Album[];
}

export interface PlaylistDetail { playlist: Playlist; tracks: Page<Track> }
export interface AlbumDetail { album: Album; tracks: Track[] }
export interface ArtistDetail {
  artist: Artist;
  genres: string[];
  /** May be empty: Spotify withholds this from some developer apps. */
  topTracks: Track[];
  albums: Album[];
}

export interface SearchResults { tracks: Track[]; albums: Album[]; artists: Artist[]; playlists: Playlist[] }

export interface Device {
  id: string;
  name: string;
  /** "computer", "speaker", "smartphone", "tv", … lower case. */
  kind: string;
  isActive: boolean;
  /** This app's own Connect device ("Anacrusis"). */
  isThisDevice: boolean;
  volumePercent: number | null;
}

/** Sent on every change and about once a second; interpolate between them. */
export interface PositionUpdate {
  positionMs: number;
  playing: boolean;
  /** Unix epoch ms when positionMs was true (compare with Date.now()). */
  sentAtMs: number;
}

export type ShuffleMode = 'off' | 'on' | 'smart';
export type RepeatMode = 'off' | 'context' | 'track';

export interface PlaybackState {
  track: Track | null;
  contextUri: Uri | null;
  position: PositionUpdate;
  loading: boolean;
  /** 0–100. */
  volume: number;
  shuffle: ShuffleMode;
  repeat: RepeatMode;
  /** The device that is playing, if any. */
  device: Device | null;
}

/** Either a context (optionally starting at offsetUri or offsetIndex) or a list of track URIs. */
export interface PlayRequest {
  contextUri: Uri | null;
  uris: Uri[] | null;
  offsetUri: Uri | null;
  offsetIndex: number | null;
  positionMs: number | null;
}

export interface Queue { current: Track | null; items: Track[] }

export interface AuthStatus {
  state: 'signedOut' | 'signingIn' | 'signedIn';
  hasClientId: boolean;
  userName: string | null;
  /** Where config.toml is looked up, for setup help. */
  configPath: string;
  /** Sign-in progress or failure, to show the user. */
  message: string | null;
}

export interface ConnectionStatus {
  state: 'connecting' | 'online' | 'reconnecting' | 'offline';
  message: string | null;
}

export interface Word { text: string; start: number; end: number }
export interface Romanized { text: string; words: Word[] }

export interface LyricLine {
  start: number;
  end: number | null;
  text: string;
  /** Empty when the line is only timed as a whole. Texts concatenate to `text`. */
  words: Word[];
  /** Present when `text` can be romanized; show it when settings.romanize is on. */
  romanized: Romanized | null;
}

export type Lyrics =
  | { kind: 'none' }
  | { kind: 'loading' }
  | { kind: 'synced'; wordSynced: boolean; source: string; credit: string | null; lines: LyricLine[] }
  | { kind: 'plain'; source: string; credit: string | null; text: string; romanized: string | null }
  | { kind: 'instrumental' }
  | { kind: 'notFound' }
  | { kind: 'error'; message: string };

export interface LyricsState {
  trackUri: Uri | null;
  /** User's timing correction for this track; positive shows lyrics later. */
  offsetMs: number;
  /** Some text has a romanized form, so the toggle is meaningful. */
  romanizable: boolean;
  lyrics: Lyrics;
}

export interface LastView { view: ViewName; uri: Uri | null }

/** Persisted by the engine. Pins change through setPinned, offsets through setLyricsOffset. */
export interface Settings {
  volume: number;
  lastView: LastView;
  romanize: boolean;
  lyricsOffsets: Record<Uri, number>;
  pinnedPlaylists: Uri[];
  pinnedTracks: Uri[];
  levelling: boolean;
  /** Play through the lossless player whenever it is set up and paired. */
  lossless: boolean;
  /** Public, unlike the keys, which are never sent to the UI. */
  clientId: string | null;
  hasSpicyKey: boolean;
}

/** Omitted or null fields are left unchanged. */
export type SettingsPatch = Partial<Pick<Settings, 'volume' | 'lastView' | 'romanize' | 'levelling' | 'lossless'>>;

export interface Snapshot {
  auth: AuthStatus;
  connection: ConnectionStatus;
  playback: PlaybackState;
  queue: Queue;
  lyrics: LyricsState;
  settings: Settings;
}

/** The looping clip Spotify pairs with some tracks; `video` is false for a still. */
export interface Canvas { url: string; video: boolean }

/** The backup player (Spotify Soloist); `message` says why it is not up. */
export interface BackupStatus { installed: boolean; hasKey: boolean; running: boolean; paired: boolean; message: string | null }

export interface LibraryChange { kind: 'liked' | 'playlists' | 'albums' | 'artists' | 'playlist'; uri: Uri | null }

export type ErrorCode =
  | 'notImplemented' | 'notSignedIn' | 'noClientId' | 'offline'
  | 'rateLimited' | 'notFound' | 'forbidden' | 'internal';

/** Every rejected command rejects with this shape; also sent as the `error` event. */
export interface BackendError { code: ErrorCode; message: string }

/** Tauri event names are these keys prefixed with "anacrusis:". */
export interface BackendEvents {
  auth: AuthStatus;
  connection: ConnectionStatus;
  playback: PlaybackState;
  position: PositionUpdate;
  queue: Queue;
  devices: Device[];
  lyrics: LyricsState;
  settings: Settings;
  libraryChanged: LibraryChange;
  error: BackendError;
}

/**
 * Command names are the method names in snake_case. Subscribe with `on` first,
 * then call getSnapshot, so no change is missed.
 */
export interface Backend {
  readonly kind: 'tauri' | 'mock';
  on<E extends keyof BackendEvents>(event: E, handler: (payload: BackendEvents[E]) => void): () => void;

  getSnapshot(): Promise<Snapshot>;
  getAuthStatus(): Promise<AuthStatus>;
  /** Resolves once signed in; progress arrives as `auth` events. */
  signIn(): Promise<void>;
  signOut(): Promise<void>;

  play(request: PlayRequest): Promise<void>;
  pause(): Promise<void>;
  resume(): Promise<void>;
  next(): Promise<void>;
  previous(): Promise<void>;
  seek(positionMs: number): Promise<void>;
  setVolume(percent: number): Promise<void>;
  setShuffle(mode: ShuffleMode): Promise<void>;
  setRepeat(mode: RepeatMode): Promise<void>;

  getHome(): Promise<HomeData>;
  getLikedTracks(offset: number, limit: number): Promise<Page<Track>>;
  getSavedAlbums(offset: number, limit: number): Promise<Page<Album>>;
  getFollowedArtists(offset: number, limit: number): Promise<Page<Artist>>;
  getPlaylists(offset: number, limit: number): Promise<Page<Playlist>>;
  /** Spotify's own mixes and playlists: played lately, or saved. */
  getMixes(): Promise<Playlist[]>;

  /** The playlist with its first page of tracks. */
  getPlaylist(uri: Uri): Promise<PlaylistDetail>;
  getPlaylistTracks(uri: Uri, offset: number, limit: number): Promise<Page<Track>>;
  getAlbum(uri: Uri): Promise<AlbumDetail>;
  getArtist(uri: Uri): Promise<ArtistDetail>;

  createPlaylist(name: string): Promise<Playlist>;
  renamePlaylist(uri: Uri, name: string): Promise<void>;
  deletePlaylist(uri: Uri): Promise<void>;
  addToPlaylist(uri: Uri, trackUris: Uri[]): Promise<void>;
  /** Removes every occurrence of each track, as Spotify does. */
  removeFromPlaylist(uri: Uri, trackUris: Uri[]): Promise<void>;
  /** Moves the item at `from` so that it ends up at index `to`. */
  reorderPlaylist(uri: Uri, from: number, to: number): Promise<void>;

  setLiked(uri: Uri, liked: boolean): Promise<void>;
  setAlbumSaved(uri: Uri, saved: boolean): Promise<void>;
  setArtistFollowed(uri: Uri, followed: boolean): Promise<void>;
  setPlaylistFollowed(uri: Uri, followed: boolean): Promise<void>;
  setPinned(kind: 'playlist' | 'track', uri: Uri, pinned: boolean): Promise<void>;

  search(query: string): Promise<SearchResults>;

  getQueue(): Promise<Queue>;
  addToQueue(uri: Uri): Promise<void>;
  /** Skips ahead to `queue.items[index]`. */
  skipToQueueIndex(index: number): Promise<void>;

  getDevices(): Promise<Device[]>;
  transferPlayback(deviceId: string): Promise<void>;

  getLyrics(): Promise<LyricsState>;
  /** Fetches the current track's lyrics again, skipping the cache. */
  reloadLyrics(): Promise<void>;
  setLyricsOffset(uri: Uri, offsetMs: number): Promise<void>;

  /** null when the track has none or it cannot be fetched. */
  getCanvas(uri: Uri): Promise<Canvas | null>;

  getBackup(): Promise<BackupStatus>;
  /** Downloads Spotify's build and checks its signature. */
  installBackup(): Promise<BackupStatus>;
  setBackupKey(key: string): Promise<BackupStatus>;
  startBackup(): Promise<BackupStatus>;
  removeBackup(): Promise<BackupStatus>;

  /** Puts the app window in or out of full screen. */
  setFullscreen(full: boolean): Promise<void>;
  isFullscreen(): Promise<boolean>;
  /** Give the window keyboard focus again, as macOS drops it across full screen changes. */
  focusWindow(): Promise<void>;

  getSettings(): Promise<Settings>;
  /** Saved to config.toml. Changing it signs out. */
  setClientId(id: string): Promise<AuthStatus>;
  /** Saved to config.toml; an empty key removes it. */
  setSpicyKey(key: string): Promise<Settings>;
  /** Opens one of the sites Anacrusis names, in the default browser. */
  openLink(url: string): Promise<void>;
  /** Shows config.toml in Finder. */
  showConfig(): Promise<void>;
  updateSettings(patch: SettingsPatch): Promise<Settings>;
}
