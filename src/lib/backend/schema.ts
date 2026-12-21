// Runtime shape checks for the contract, used by tests. `obj<T>` is typed so a
// field added to types.ts without one here (or the reverse) fails `npm run check`.
import type * as t from './types';

export type Check<T> = ((value: unknown, path: string, out: string[]) => void) & { _type?: T };

export const errors = (check: Check<unknown>, value: unknown): string[] => {
  const out: string[] = [];
  check(value, '$', out);
  return out;
};

const primitive = <T>(type: string): Check<T> => (v, path, out) => {
  if (typeof v !== type) out.push(`${path}: expected ${type}`);
};
const str = primitive<string>('string');
const num = primitive<number>('number');
const bool = primitive<boolean>('boolean');
const oneOf = <T extends string>(...values: T[]): Check<T> => (v, path, out) => {
  if (!values.includes(v as T)) out.push(`${path}: expected one of ${values.join('|')}`);
};
const nullable = <T>(check: Check<T>): Check<T | null> => (v, path, out) => {
  if (v !== null) check(v, path, out);
};
export const list = <T>(check: Check<T>): Check<T[]> => (v, path, out) => {
  if (!Array.isArray(v)) out.push(`${path}: expected array`);
  else v.forEach((item, i) => check(item, `${path}[${i}]`, out));
};
const isObject = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
export const obj = <T>(shape: { [K in keyof T]-?: Check<T[K]> }): Check<T> => (v, path, out) => {
  if (!isObject(v)) return void out.push(`${path}: expected object`);
  const checks = shape as Record<string, Check<unknown>>;
  for (const key of Object.keys(v)) if (!(key in checks)) out.push(`${path}.${key}: unexpected field`);
  for (const [key, check] of Object.entries(checks)) {
    if (!(key in v)) out.push(`${path}.${key}: missing`);
    else check(v[key], `${path}.${key}`, out);
  }
};
const record = <T>(check: Check<T>): Check<Record<string, T>> => (v, path, out) => {
  if (!isObject(v)) return void out.push(`${path}: expected object`);
  for (const [key, item] of Object.entries(v)) check(item, `${path}.${key}`, out);
};

const artistRef = obj<t.ArtistRef>({ uri: str, name: str });
export const track = obj<t.Track>({
  uri: str, title: str, artists: list(artistRef), album: obj<t.AlbumRef>({ uri: str, name: str }),
  durationMs: num, coverUrl: nullable(str), explicit: bool, playable: bool, liked: nullable(bool), addedAt: nullable(str),
});
export const album = obj<t.Album>({
  uri: str, name: str, artists: list(artistRef), coverUrl: nullable(str),
  year: nullable(num), trackCount: nullable(num), saved: nullable(bool),
});
export const artist = obj<t.Artist>({ uri: str, name: str, coverUrl: nullable(str), followed: nullable(bool) });
export const playlist = obj<t.Playlist>({
  uri: str, name: str, description: str, owner: str, trackCount: num, coverUrl: nullable(str),
  editable: bool, followed: bool, pinned: bool,
});
export const page = <T>(item: Check<T>) => obj<t.Page<T>>({ items: list(item), offset: num, limit: num, total: num });
export const homeData = obj<t.HomeData>({
  recentlyPlayed: list(track), topTracks: list(track), topArtists: list(artist), playlists: list(playlist), albums: list(album),
});
export const playlistDetail = obj<t.PlaylistDetail>({ playlist, tracks: page(track) });
export const albumDetail = obj<t.AlbumDetail>({ album, tracks: list(track) });
export const artistDetail = obj<t.ArtistDetail>({ artist, genres: list(str), topTracks: list(track), albums: list(album) });
export const searchResults = obj<t.SearchResults>({
  tracks: list(track), albums: list(album), artists: list(artist), playlists: list(playlist),
});
export const device = obj<t.Device>({
  id: str, name: str, kind: str, isActive: bool, isThisDevice: bool, volumePercent: nullable(num),
});
export const positionUpdate = obj<t.PositionUpdate>({ positionMs: num, playing: bool, sentAtMs: num });
export const playbackState = obj<t.PlaybackState>({
  track: nullable(track), contextUri: nullable(str), position: positionUpdate, loading: bool, volume: num,
  shuffle: oneOf('off', 'on', 'smart'), repeat: oneOf('off', 'context', 'track'), device: nullable(device),
});
export const playRequest = obj<t.PlayRequest>({
  contextUri: nullable(str), uris: nullable(list(str)), offsetUri: nullable(str),
  offsetIndex: nullable(num), positionMs: nullable(num),
});
export const queue = obj<t.Queue>({ current: nullable(track), items: list(track) });
export const authStatus = obj<t.AuthStatus>({
  state: oneOf('signedOut', 'signingIn', 'signedIn'), hasClientId: bool, userName: nullable(str),
  configPath: str, message: nullable(str),
});
export const connectionStatus = obj<t.ConnectionStatus>({
  state: oneOf('connecting', 'online', 'reconnecting', 'offline'), message: nullable(str),
});

const word = obj<t.Word>({ text: str, start: num, end: num });
const lyricLine = obj<t.LyricLine>({
  start: num, end: nullable(num), text: str, words: list(word),
  romanized: nullable(obj<t.Romanized>({ text: str, words: list(word) })),
});
type Kind<K> = Extract<t.Lyrics, { kind: K }>;
const lyricsKinds: { [K in t.Lyrics['kind']]: Check<Kind<K>> } = {
  none: obj<Kind<'none'>>({ kind: oneOf('none') }),
  loading: obj<Kind<'loading'>>({ kind: oneOf('loading') }),
  synced: obj<Kind<'synced'>>({
    kind: oneOf('synced'), wordSynced: bool, source: str, credit: nullable(str), lines: list(lyricLine),
  }),
  plain: obj<Kind<'plain'>>({ kind: oneOf('plain'), source: str, credit: nullable(str), text: str, romanized: nullable(str) }),
  instrumental: obj<Kind<'instrumental'>>({ kind: oneOf('instrumental') }),
  notFound: obj<Kind<'notFound'>>({ kind: oneOf('notFound') }),
  error: obj<Kind<'error'>>({ kind: oneOf('error'), message: str }),
};
const lyrics: Check<t.Lyrics> = (v, path, out) => {
  const check = isObject(v) ? (lyricsKinds as Record<string, Check<unknown>>)[v.kind as string] : undefined;
  if (check) check(v, path, out);
  else out.push(`${path}.kind: unknown lyrics kind`);
};
export const lyricsState = obj<t.LyricsState>({ trackUri: nullable(str), offsetMs: num, romanizable: bool, lyrics });

export const viewName = oneOf<t.ViewName>(
  'home', 'search', 'liked', 'playlist', 'album', 'artist', 'queue', 'devices', 'lyrics', 'settings',
);
export const settings = obj<t.Settings>({
  volume: num, lastView: obj<t.LastView>({ view: viewName, uri: nullable(str) }), romanize: bool,
  lyricsOffsets: record(num), pinnedPlaylists: list(str), pinnedTracks: list(str),
  levelling: bool, lossless: bool, clientId: nullable(str), hasSpicyKey: bool,
});
export const snapshot = obj<t.Snapshot>({
  auth: authStatus, connection: connectionStatus, playback: playbackState, queue, lyrics: lyricsState, settings,
});
export const libraryChange = obj<t.LibraryChange>({
  kind: oneOf('liked', 'playlists', 'albums', 'artists', 'playlist'), uri: nullable(str),
});
export const backendError = obj<t.BackendError>({
  code: oneOf('notImplemented', 'notSignedIn', 'noClientId', 'offline', 'rateLimited', 'notFound', 'forbidden', 'internal'),
  message: str,
});
