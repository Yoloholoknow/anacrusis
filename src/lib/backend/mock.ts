// Sample-data backend for running the UI in a plain browser. It behaves like the
// engine: it owns the state, runs a playing clock and announces every change.
// Never used inside Tauri (see ./index.ts).
import type { Params } from '../params';
import { catalogue, cover, lyricLines, plainText } from './sample';
import {
  LIKED_CONTEXT, type Album, type Artist, type AuthStatus, type Backend, type BackendError, type BackendEvents,
  type ConnectionStatus, type Device, type ErrorCode, type LibraryChange, type LyricsState, type Page,
  type PlaybackState, type Playlist, type PositionUpdate, type Queue, type RepeatMode, type Settings,
  type ShuffleMode, type Track, type Uri,
} from './types';

export interface MockBackend extends Backend {
  /** Stops the clock. */
  dispose(): void;
}

const DELAY_MS = 30;
// The engine waits this long after a track change before fetching lyrics.
const LYRICS_MS = 250;
// Spotify never lists more upcoming songs than this.
const QUEUE_LIMIT = 20;
const failure = (code: ErrorCode, message: string): BackendError => ({ code, message });
const never = new Promise<never>(() => {});

export function createMockBackend(params: Params): MockBackend {
  const { scenario } = params;
  const empty = scenario === 'empty';
  const data = catalogue(scenario);
  if (empty) Object.assign(data, { artists: [], albums: [], tracks: [], playlists: [], liked: [] });
  const liked = new Set(data.liked);
  const byUri = new Map(data.tracks.map((t) => [t.uri, t]));

  const listeners = new Map<string, Set<(payload: unknown) => void>>();
  const emit = <E extends keyof BackendEvents>(event: E, payload: BackendEvents[E]) =>
    listeners.get(event)?.forEach((handler) => handler(structuredClone(payload)));

  let signedIn = scenario !== 'signedOut' && scenario !== 'noClientId';
  let signingIn = false;
  const auth = (): AuthStatus => ({
    state: signedIn ? 'signedIn' : signingIn ? 'signingIn' : 'signedOut',
    hasClientId: settings.clientId !== null,
    userName: signedIn ? 'you' : null,
    configPath: '~/Library/Application Support/anacrusis/config.toml',
    message: null,
  });
  const connection: ConnectionStatus =
    scenario === 'offline' ? { state: 'offline', message: 'No internet connection' } : { state: 'online', message: null };

  const devices: Device[] = [
    { id: 'anacrusis', name: 'Anacrusis', kind: 'computer', isActive: true, isThisDevice: true, volumePercent: 70 },
    { id: 'kitchen', name: 'Kitchen speaker', kind: 'speaker', isActive: false, isThisDevice: false, volumePercent: 40 },
    { id: 'phone', name: 'Phone', kind: 'smartphone', isActive: false, isThisDevice: false, volumePercent: null },
  ];
  const activeDevice = () => devices.find((d) => d.isActive) ?? null;

  const settings: Settings = {
    volume: 70,
    lastView: { view: params.view, uri: params.uri },
    romanize: false,
    lyricsOffsets: {},
    pinnedPlaylists: empty ? [] : ['spotify:playlist:p0'],
    pinnedTracks: [],
    levelling: false,
    lossless: true,
    clientId: scenario === 'noClientId' ? null : '0123456789abcdef0123456789abcdef',
    hasSpicyKey: false,
  };

  // Playback: `context` is the list playback came from, `upcoming` what plays next.
  let context: Track[] = data.playlistTracks.get('spotify:playlist:p0') ?? [];
  let contextUri: Uri | null = 'spotify:playlist:p0';
  let current: Track | null = null;
  let upcoming: Track[] = [];
  let fullscreen = false;
  const backup = { installed: false, hasKey: false, running: false, paired: false, message: null as string | null };
  let queued = 0; // how many leading `upcoming` entries the user queued
  let history: Track[] = [];
  let contextTrack: Uri | null = null; // where `context` resumes after queued tracks
  let created = 0;
  let shuffle: ShuffleMode = 'off';
  let repeat: RepeatMode = 'off';
  let playing = false;
  let anchorMs = 0;
  let anchorAt = Date.now();
  if (signedIn && !empty) {
    current = context[0];
    contextTrack = current?.uri ?? null;
    upcoming = context.slice(1);
    playing = !params.paused && scenario !== 'offline' && scenario !== 'loading';
    anchorMs = params.t ?? 0;
  }

  const positionMs = () => Math.min(current?.durationMs ?? 0, anchorMs + (playing ? Date.now() - anchorAt : 0));
  const position = (): PositionUpdate => ({ positionMs: positionMs(), playing, sentAtMs: Date.now() });
  const setClock = (ms: number, nowPlaying = playing) => {
    anchorMs = ms;
    anchorAt = Date.now();
    playing = nowPlaying;
  };

  const out = (track: Track): Track => ({ ...track, liked: liked.has(track.uri) });
  const playlistOut = (p: Playlist): Playlist => ({
    ...p,
    trackCount: data.playlistTracks.get(p.uri)?.length ?? 0,
    pinned: settings.pinnedPlaylists.includes(p.uri),
  });
  const playback = (): PlaybackState => ({
    track: current && out(current),
    contextUri: current ? contextUri : null,
    position: position(),
    loading: false,
    volume: settings.volume,
    shuffle,
    repeat,
    device: current ? activeDevice() : null,
  });
  const queue = (): Queue => ({ current: current && out(current), items: upcoming.slice(0, QUEUE_LIMIT).map(out) });

  const lyrics = (): LyricsState => {
    const trackUri = current?.uri ?? null;
    const state = (value: LyricsState['lyrics'], romanizable = false): LyricsState => ({
      trackUri,
      offsetMs: trackUri ? (settings.lyricsOffsets[trackUri] ?? 0) : 0,
      romanizable,
      lyrics: value,
    });
    if (!current) return state({ kind: 'none' });
    if (scenario === 'loading' || fetching === trackUri) return state({ kind: 'loading' });
    if (scenario === 'offline' || scenario === 'error') return state({ kind: 'error', message: 'Lyrics could not be loaded' });
    if (scenario === 'noLyrics') return state({ kind: 'notFound' });
    if (scenario === 'instrumental') return state({ kind: 'instrumental' });
    if (scenario === 'plainLyrics') return state({ kind: 'plain', source: 'lrclib', credit: null, text: plainText(), romanized: null });
    const cjk = scenario === 'cjk';
    const wordSynced = scenario !== 'lineLyrics';
    return state(
      {
        kind: 'synced',
        wordSynced,
        source: wordSynced ? 'spicy' : 'lrclib',
        credit: wordSynced ? 'Sample lyrics, synced by the mock' : null,
        lines: lyricLines(cjk, current.durationMs, wordSynced),
      },
      cjk,
    );
  };

  const announce = () => {
    emit('playback', playback());
    emit('position', position());
  };
  /** The track whose lyrics are still on their way. */
  let fetching: Uri | null = null;
  let fetchTimer: ReturnType<typeof setTimeout> | undefined;
  const announceTrack = () => {
    clearTimeout(fetchTimer);
    fetching = current?.uri ?? null;
    announce();
    emit('queue', queue());
    emit('lyrics', lyrics());
    if (!current) return;
    fetchTimer = setTimeout(() => {
      fetching = null;
      emit('lyrics', lyrics());
    }, LYRICS_MS);
  };

  const start = (track: Track) => {
    current = track;
    setClock(0, true);
  };
  const advance = () => {
    if (!upcoming.length && repeat === 'context') upcoming = [...context];
    const next = upcoming.shift();
    if (next) {
      if (current) history.push(current);
      if (queued) queued--;
      else contextTrack = next.uri;
      start(next);
    } else setClock(0, false);
    announceTrack();
  };

  let ticks = 0;
  const timer = setInterval(() => {
    if (!current || !playing) return;
    if (anchorMs + Date.now() - anchorAt >= current.durationMs) {
      if (repeat === 'track') {
        setClock(0);
        announceTrack();
      } else advance();
    } else if (++ticks % 4 === 0) emit('position', position());
  }, 250);

  /** Resolves `work()` after a short delay, as IPC would. */
  const reply = <T>(work: () => T): Promise<T> =>
    new Promise((resolve, reject) =>
      setTimeout(() => {
        try {
          resolve(structuredClone(work()));
        } catch (e) {
          reject(e);
        }
      }, DELAY_MS),
    );
  const requireOnline = () => {
    if (!signedIn) throw failure('notSignedIn', 'Sign in to Spotify first');
    if (scenario === 'offline') throw failure('offline', 'No internet connection');
    if (scenario === 'error') throw failure('internal', 'Spotify returned an unexpected error');
  };
  /** A read from Spotify: never finishes in the `loading` scenario. */
  const load = <T>(work: () => T): Promise<T> =>
    scenario === 'loading' ? never : reply(() => (requireOnline(), work()));
  const act = (work: () => void): Promise<void> => reply(() => (requireOnline(), work()));

  const pageOf = <T>(all: T[], offset: number, limit: number): Page<T> => ({
    items: all.slice(offset, offset + limit), offset, limit, total: all.length,
  });
  const found = <T>(value: T | undefined): T => {
    if (value === undefined) throw failure('notFound', 'Not found');
    return value;
  };
  const playlist = (uri: Uri) => found(data.playlists.find((p) => p.uri === uri));
  const album = (uri: Uri) => found(data.albums.find((a) => a.uri === uri));
  const artist = (uri: Uri) => found(data.artists.find((a) => a.uri === uri));
  const playlistItems = (uri: Uri) => (playlist(uri), data.playlistTracks.get(uri) ?? []);
  const likedTracks = () => [...liked].flatMap((uri) => byUri.get(uri) ?? []);
  const artistTracks = (uri: Uri) => data.tracks.filter((t) => t.artists.some((a) => a.uri === uri)).slice(0, 10);
  const contextTracks = (uri: Uri): Track[] => {
    if (uri === LIKED_CONTEXT) return likedTracks();
    if (uri.startsWith('spotify:album:')) return data.albumTracks.get(uri) ?? [];
    if (uri.startsWith('spotify:artist:')) return artistTracks(uri);
    return playlistItems(uri);
  };
  const changed = (kind: LibraryChange['kind'], uri: Uri | null = null) => emit('libraryChanged', { kind, uri });
  const editablePlaylist = (uri: Uri) => {
    if (!playlist(uri).editable) throw failure('forbidden', 'You cannot edit this playlist');
    return playlistItems(uri);
  };
  const setPlaylist = (uri: Uri, items: Track[]) => {
    data.playlistTracks.set(uri, items);
    changed('playlist', uri);
  };
  const saveSettings = () => emit('settings', settings);

  // A deterministic shuffle keeps screenshots stable.
  const reshuffle = () => {
    const rest = upcoming.slice(queued);
    const ordered =
      shuffle === 'off'
        ? context.slice(context.findIndex((t) => t.uri === contextTrack) + 1)
        : rest.map((t, i) => [(i * 7919) % 101, t] as const).sort((a, b) => a[0] - b[0]).map(([, t]) => t);
    upcoming = [...upcoming.slice(0, queued), ...ordered];
  };

  const backend: MockBackend = {
    kind: 'mock',
    on(event, handler) {
      const set = listeners.get(event) ?? new Set();
      listeners.set(event, set.add(handler as (payload: unknown) => void));
      return () => void set.delete(handler as (payload: unknown) => void);
    },
    dispose: () => {
      clearInterval(timer);
      clearTimeout(fetchTimer);
    },

    getSnapshot: () =>
      reply(() => ({ auth: auth(), connection, playback: playback(), queue: queue(), lyrics: lyrics(), settings })),
    getAuthStatus: () => reply(auth),
    signIn: async () => {
      await reply(() => {
        if (settings.clientId === null) throw failure('noClientId', 'Add your Spotify client ID first');
        signingIn = true;
        emit('auth', auth());
      });
      await new Promise((resolve) => setTimeout(resolve, 300));
      signingIn = false;
      signedIn = true;
      current = context[0] ?? null;
      contextTrack = current?.uri ?? null;
      upcoming = context.slice(1);
      emit('auth', auth());
      changed('playlists');
      announceTrack();
    },
    signOut: () =>
      reply(() => {
        signedIn = false;
        current = null;
        upcoming = [];
        history = [];
        queued = 0;
        contextTrack = null;
        setClock(0, false);
        emit('auth', auth());
        changed('playlists');
        announceTrack();
      }),

    play: (request) =>
      act(() => {
        const tracks = request.contextUri
          ? contextTracks(request.contextUri)
          : (request.uris ?? []).map((uri) => found(byUri.get(uri)));
        const at = request.offsetUri ? tracks.findIndex((t) => t.uri === request.offsetUri) : (request.offsetIndex ?? 0);
        const index = Math.max(0, at);
        const first = found(tracks[index]); // fail before changing anything
        context = tracks;
        contextUri = request.contextUri;
        contextTrack = first.uri;
        start(first);
        upcoming = context.slice(index + 1);
        queued = 0;
        history = [];
        if (shuffle !== 'off') reshuffle();
        if (request.positionMs !== null) setClock(request.positionMs);
        announceTrack();
      }),
    pause: () => act(() => (setClock(positionMs(), false), announce())),
    resume: () => act(() => (current && setClock(positionMs(), true), announce())),
    next: () => act(advance),
    previous: () =>
      act(() => {
        const last = positionMs() > 3000 ? undefined : history.pop();
        if (last) {
          if (current) {
            upcoming.unshift(current);
            if (queued) queued++;
          }
          if (context.some((t) => t.uri === last.uri)) contextTrack = last.uri;
          start(last);
          announceTrack();
        } else {
          setClock(0);
          announce();
        }
      }),
    seek: (ms) => act(() => (setClock(Math.max(0, Math.min(ms, current?.durationMs ?? 0))), announce())),
    setVolume: (percent) =>
      act(() => {
        settings.volume = Math.max(0, Math.min(100, Math.round(percent)));
        const device = activeDevice();
        if (device) device.volumePercent = settings.volume;
        announce();
        saveSettings();
      }),
    setShuffle: (mode) =>
      act(() => {
        shuffle = mode;
        reshuffle();
        announce();
        emit('queue', queue());
      }),
    setRepeat: (mode) => act(() => ((repeat = mode), announce())),

    getHome: () =>
      load(() => ({
        recentlyPlayed: data.tracks.slice(3, 15).map(out),
        topTracks: data.tracks.slice(20, 30).map(out),
        topArtists: data.artists,
        playlists: data.playlists.slice(0, 8).map(playlistOut),
        albums: data.albums.filter((a) => a.saved),
      })),
    getLikedTracks: (offset, limit) =>
      load(() => {
        const page = pageOf(likedTracks(), offset, limit);
        return { ...page, items: page.items.map(out) };
      }),
    getSavedAlbums: (offset, limit) => load((): Page<Album> => pageOf(data.albums.filter((a) => a.saved), offset, limit)),
    getFollowedArtists: (offset, limit) => load((): Page<Artist> => pageOf(data.artists.filter((a) => a.followed), offset, limit)),
    getPlaylists: (offset, limit) =>
      load(() => pageOf(data.playlists.filter((p) => p.followed).map(playlistOut), offset, limit)),

    getMixes: () =>
      load(() =>
        data.playlists.slice(0, 3).map((p, i) => ({ ...playlistOut(p), name: `Daily Mix ${i + 1}`, owner: 'Spotify', editable: false })),
      ),

    getPlaylist: (uri) =>
      load(() => ({ playlist: playlistOut(playlist(uri)), tracks: pageOf(playlistItems(uri).map(out), 0, 100) })),
    getPlaylistTracks: (uri, offset, limit) => load(() => pageOf(playlistItems(uri).map(out), offset, limit)),
    getAlbum: (uri) => load(() => ({ album: album(uri), tracks: (data.albumTracks.get(uri) ?? []).map(out) })),
    getArtist: (uri) =>
      load(() => ({
        artist: artist(uri),
        genres: ['dream pop', 'ambient folk'],
        topTracks: artistTracks(uri).map(out),
        albums: data.albums.filter((a) => a.artists.some((r) => r.uri === uri)),
      })),

    createPlaylist: (name) =>
      reply(() => {
        requireOnline();
        const uri = `spotify:playlist:new${created++}`;
        const playlist: Playlist = {
          uri, name, description: '', owner: 'you', trackCount: 0, coverUrl: cover(name),
          editable: true, followed: true, pinned: false,
        };
        data.playlists.unshift(playlist);
        data.playlistTracks.set(uri, []);
        changed('playlists');
        return playlist;
      }),
    renamePlaylist: (uri, name) =>
      act(() => {
        editablePlaylist(uri);
        playlist(uri).name = name;
        changed('playlists');
        changed('playlist', uri);
      }),
    deletePlaylist: (uri) =>
      act(() => {
        data.playlists.splice(data.playlists.indexOf(playlist(uri)), 1);
        changed('playlists');
      }),
    addToPlaylist: (uri, trackUris) =>
      act(() => setPlaylist(uri, [...editablePlaylist(uri), ...trackUris.map((u) => found(byUri.get(u)))])),
    removeFromPlaylist: (uri, trackUris) =>
      act(() => setPlaylist(uri, editablePlaylist(uri).filter((t) => !trackUris.includes(t.uri)))),
    reorderPlaylist: (uri, from, to) =>
      act(() => {
        const items = [...editablePlaylist(uri)];
        const [moved] = items.splice(from, 1);
        items.splice(to, 0, found(moved));
        setPlaylist(uri, items);
      }),

    setLiked: (uri, value) =>
      act(() => {
        if (value) liked.add(uri);
        else liked.delete(uri);
        changed('liked', uri);
        if (current?.uri === uri) announce();
      }),
    setAlbumSaved: (uri, saved) => act(() => ((album(uri).saved = saved), changed('albums', uri))),
    setArtistFollowed: (uri, followed) => act(() => ((artist(uri).followed = followed), changed('artists', uri))),
    setPlaylistFollowed: (uri, followed) => act(() => ((playlist(uri).followed = followed), changed('playlists', uri))),
    setPinned: (kind, uri, pinned) =>
      reply(() => {
        const key = kind === 'playlist' ? 'pinnedPlaylists' : 'pinnedTracks';
        settings[key] = [...settings[key].filter((u) => u !== uri), ...(pinned ? [uri] : [])];
        saveSettings();
        changed(kind === 'playlist' ? 'playlists' : 'liked', uri);
      }),

    search: (query) =>
      load(() => {
        const q = query.trim().toLowerCase();
        const match = (name: string) => q !== '' && name.toLowerCase().includes(q);
        return {
          tracks: data.tracks.filter((t) => match(`${t.title} ${t.artists.map((a) => a.name).join(' ')}`)).slice(0, 20).map(out),
          albums: data.albums.filter((a) => match(a.name)).slice(0, 12),
          artists: data.artists.filter((a) => match(a.name)).slice(0, 12),
          playlists: data.playlists.filter((p) => match(p.name)).slice(0, 12).map(playlistOut),
        };
      }),

    getQueue: () => load(queue),
    addToQueue: (uri) =>
      act(() => {
        upcoming.splice(queued++, 0, found(byUri.get(uri)));
        emit('queue', queue());
      }),
    skipToQueueIndex: (index) =>
      act(() => {
        found(upcoming[index]);
        if (current) history.push(current);
        const [next] = upcoming.splice(0, index + 1).slice(-1);
        if (index >= queued) contextTrack = next.uri;
        queued = Math.max(0, queued - index - 1);
        start(next);
        announceTrack();
      }),

    getDevices: () => load(() => devices),
    transferPlayback: (id) =>
      act(() => {
        found(devices.find((d) => d.id === id));
        devices.forEach((d) => (d.isActive = d.id === id));
        emit('devices', devices);
        announce();
      }),

    getLyrics: () => reply(lyrics),
    reloadLyrics: () => act(() => emit('lyrics', lyrics())),
    setLyricsOffset: (uri, offsetMs) =>
      reply(() => {
        settings.lyricsOffsets[uri] = offsetMs;
        saveSettings();
        emit('lyrics', lyrics());
      }),

    getBackup: () => reply(() => ({ ...backup })),
    installBackup: () => reply(() => ({ ...Object.assign(backup, { installed: true }) })),
    setBackupKey: (key) => reply(() => ({ ...Object.assign(backup, { hasKey: key.trim().length > 0 }) })),
    startBackup: () => reply(() => ({ ...Object.assign(backup, { running: true }) })),
    removeBackup: () => reply(() => ({ ...Object.assign(backup, { installed: false, hasKey: false, running: false }) })),

    // Sample data carries no clips, unless the URL names one.
    getCanvas: () => reply(() => (params.clip ? { url: params.clip, video: !params.clip.endsWith('.jpg') } : null)),
    setFullscreen: (full) => reply(() => void (fullscreen = full)),
    isFullscreen: () => reply(() => fullscreen),
    focusWindow: () => reply(() => undefined),

    getSettings: () => reply(() => settings),
    setClientId: (id) =>
      reply(() => {
        const next = id.trim();
        if (!/^[a-z0-9]{32}$/i.test(next)) throw failure('internal', 'A client ID is 32 letters and numbers.');
        if (settings.clientId !== null && settings.clientId !== next) signedIn = false;
        settings.clientId = next;
        emit('auth', auth());
        emit('settings', settings);
        return auth();
      }),
    // There is no browser or Finder to hand off to: leave a trace for the tests.
    openLink: (url) => reply(() => void (document.documentElement.dataset.opened = url)),
    showConfig: () => reply(() => void (document.documentElement.dataset.opened = 'config')),
    setSpicyKey: (key) =>
      reply(() => {
        settings.hasSpicyKey = key.trim().length > 0;
        emit('settings', settings);
        return settings;
      }),
    updateSettings: (patch) =>
      reply(() => {
        Object.assign(settings, Object.fromEntries(Object.entries(patch).filter(([, v]) => v != null)));
        saveSettings();
        return settings;
      }),
  };
  return backend;
}
