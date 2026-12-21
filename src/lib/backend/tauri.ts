// The real backend: every method is a Tauri command, every event a Tauri event.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { Backend, BackendError, BackendEvents } from './types';

// Tauri's own failures (bad arguments, a panic, an unknown command) are plain
// strings; the UI only deals in BackendError.
const asBackendError = (error: unknown): BackendError =>
  typeof error === 'object' && error !== null && 'code' in error && 'message' in error
    ? (error as BackendError)
    : { code: 'internal', message: String(error) };

// The Rust commands take integers and reject anything else.
const whole = (value: number, max = Number.MAX_SAFE_INTEGER) => Math.round(Math.max(0, Math.min(max, value)));
const optional = (value: number | null) => (value === null ? null : whole(value));
const page = (offset: number, limit: number) => ({ offset: whole(offset), limit: whole(limit) });

export function createTauriBackend(): Backend {
  // Async, so a failure to even reach the window arrives as a rejection too.
  const onWindow = async <T>(run: (window: ReturnType<typeof getCurrentWindow>) => Promise<T>): Promise<T> => {
    try {
      return await run(getCurrentWindow());
    } catch (error) {
      throw asBackendError(error);
    }
  };
  const call = <T>(command: string, args?: Record<string, unknown>) =>
    invoke<T>(command, args).catch((error: unknown) => Promise.reject(asBackendError(error)));
  // Registering a listener is itself IPC; getSnapshot waits for all of them.
  const subscribing: Promise<unknown>[] = [];

  return {
    kind: 'tauri',
    on<E extends keyof BackendEvents>(event: E, handler: (payload: BackendEvents[E]) => void) {
      const unlisten = listen<BackendEvents[E]>(`anacrusis:${event}`, (e) => handler(e.payload)).catch((error: unknown) => {
        console.warn(`could not subscribe to ${event}`, error);
        return () => {};
      });
      subscribing.push(unlisten);
      return () => void unlisten.then((stop) => stop());
    },

    getSnapshot: () => Promise.all(subscribing).then(() => call('get_snapshot')),
    getAuthStatus: () => call('get_auth_status'),
    setClientId: (id) => call('set_client_id', { id }),
    setSpicyKey: (key) => call('set_spicy_key', { key }),
    openLink: (url) => call('open_link', { url }),
    showConfig: () => call('show_config'),
    signIn: () => call('sign_in'),
    signOut: () => call('sign_out'),

    play: (request) =>
      call('play', {
        request: { ...request, offsetIndex: optional(request.offsetIndex), positionMs: optional(request.positionMs) },
      }),
    pause: () => call('pause'),
    resume: () => call('resume'),
    next: () => call('next'),
    previous: () => call('previous'),
    seek: (positionMs) => call('seek', { positionMs: whole(positionMs) }),
    setVolume: (percent) => call('set_volume', { percent: whole(percent, 100) }),
    setShuffle: (mode) => call('set_shuffle', { mode }),
    setRepeat: (mode) => call('set_repeat', { mode }),

    getHome: () => call('get_home'),
    getLikedTracks: (offset, limit) => call('get_liked_tracks', page(offset, limit)),
    getSavedAlbums: (offset, limit) => call('get_saved_albums', page(offset, limit)),
    getFollowedArtists: (offset, limit) => call('get_followed_artists', page(offset, limit)),
    getPlaylists: (offset, limit) => call('get_playlists', page(offset, limit)),
    getMixes: () => call('get_mixes'),

    getPlaylist: (uri) => call('get_playlist', { uri }),
    getPlaylistTracks: (uri, offset, limit) => call('get_playlist_tracks', { uri, ...page(offset, limit) }),
    getAlbum: (uri) => call('get_album', { uri }),
    getArtist: (uri) => call('get_artist', { uri }),

    createPlaylist: (name) => call('create_playlist', { name }),
    renamePlaylist: (uri, name) => call('rename_playlist', { uri, name }),
    deletePlaylist: (uri) => call('delete_playlist', { uri }),
    addToPlaylist: (uri, trackUris) => call('add_to_playlist', { uri, trackUris }),
    removeFromPlaylist: (uri, trackUris) => call('remove_from_playlist', { uri, trackUris }),
    reorderPlaylist: (uri, from, to) => call('reorder_playlist', { uri, from: whole(from), to: whole(to) }),

    setLiked: (uri, liked) => call('set_liked', { uri, liked }),
    setAlbumSaved: (uri, saved) => call('set_album_saved', { uri, saved }),
    setArtistFollowed: (uri, followed) => call('set_artist_followed', { uri, followed }),
    setPlaylistFollowed: (uri, followed) => call('set_playlist_followed', { uri, followed }),
    setPinned: (kind, uri, pinned) => call('set_pinned', { kind, uri, pinned }),

    search: (query) => call('search', { query }),

    getQueue: () => call('get_queue'),
    addToQueue: (uri) => call('add_to_queue', { uri }),
    skipToQueueIndex: (index) => call('skip_to_queue_index', { index: whole(index) }),

    getDevices: () => call('get_devices'),
    transferPlayback: (deviceId) => call('transfer_playback', { deviceId }),

    getLyrics: () => call('get_lyrics'),
    reloadLyrics: () => call('reload_lyrics'),
    setLyricsOffset: (uri, offsetMs) => call('set_lyrics_offset', { uri, offsetMs: Math.round(offsetMs) }),

    getCanvas: (uri) => call('get_canvas', { uri }),
    getBackup: () => call('get_backup'),
    installBackup: () => call('install_backup'),
    setBackupKey: (key) => call('set_backup_key', { key }),
    startBackup: () => call('start_backup'),
    removeBackup: () => call('remove_backup'),

    setFullscreen: (full) => onWindow((w) => w.setFullscreen(full)),
    isFullscreen: () => onWindow((w) => w.isFullscreen()),
    // Full screen changes leave the window without a first responder for the page:
    // the window must be key again, and the web view must take the keyboard back.
    focusWindow: () =>
      onWindow(async (w) => {
        await w.setFocus();
        await getCurrentWebview().setFocus();
      }),

    getSettings: () => call('get_settings'),
    updateSettings: (patch) =>
      call('update_settings', {
        patch: patch.volume == null ? patch : { ...patch, volume: whole(patch.volume, 100) },
      }),
  };
}
