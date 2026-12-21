// The UI's one store: a read-only mirror of the engine plus view state.
import { createBackend } from './backend';
import type { BackendError, Device, Playlist, PositionUpdate, Snapshot, Uri, ViewName } from './backend/types';
import { parseParams } from './params';

export const backend = createBackend();
const params = parseParams(window.location.search);

export interface Route {
  view: ViewName;
  uri: Uri | null;
  /** Where the view was scrolled to when it was left. */
  scroll?: number;
}

export interface MenuItem {
  label: string;
  icon?: string;
  run?: () => void;
  /** Opens a second level in place. */
  submenu?: () => MenuItem[];
  danger?: boolean;
  disabled?: boolean;
  /** Draws a divider above. */
  separate?: boolean;
}

export interface Dialog {
  title: string;
  body?: string;
  confirmLabel: string;
  danger?: boolean;
  /** Present for a text prompt. */
  value?: string;
  done: (result: string | null) => void;
}

export interface Toast {
  id: number;
  message: string;
}

export const app = $state({
  snapshot: null as Snapshot | null,
  devices: [] as Device[],
  route: { view: params.view as ViewName, uri: params.uri as Uri | null } as Route,
  past: [] as Route[],
  future: [] as Route[],
  error: null as BackendError | null,
  /** Bumped on every libraryChanged event; read it to reload lists. */
  libraryRevision: 0,
  /** The same, per kind of change. */
  revisions: { liked: 0, playlists: 0, albums: 0, artists: 0, playlist: 0 },
  /** Spotify's mixes; `null` until first loaded. */
  mixes: null as Playlist[] | null,
  /** null until first loaded. */
  playlists: null as Playlist[] | null,
  playlistsError: null as BackendError | null,
  /** Likes changed here, ahead of the next reload. */
  likes: {} as Record<Uri, boolean>,
  query: '',
  /** Bumped to ask the search box for focus. */
  searchFocus: 0,
  /** Bumped to ask Settings to show its list of keys. */
  keysFocus: 0,
  quickJump: false,
  menu: null as { x: number; y: number; items: MenuItem[] } | null,
  dialog: null as Dialog | null,
  toasts: [] as Toast[],
});

const remember = (route: Route) => backend.updateSettings({ lastView: { view: route.view, uri: route.uri } }).catch(report);
const scroller = () => document.querySelector<HTMLElement>('[data-scroller]');
const leaving = (): Route => ({ view: app.route.view, uri: app.route.uri, scroll: scroller()?.scrollTop ?? app.route.scroll ?? 0 });

export function navigate(view: ViewName, uri: Uri | null = null): void {
  app.menu = null;
  if (app.route.view === view && app.route.uri === uri) return;
  app.past = [...app.past.slice(-49), leaving()];
  app.future = [];
  app.route = { view, uri };
  remember(app.route);
}

export function back(): void {
  const route = app.past.at(-1);
  if (!route) {
    if (app.route.view !== 'home') navigate('home');
    return;
  }
  app.past = app.past.slice(0, -1);
  app.future = [...app.future, leaving()];
  app.route = route;
  remember(route);
}

export function forward(): void {
  const route = app.future.at(-1);
  if (!route) return;
  app.future = app.future.slice(0, -1);
  app.past = [...app.past, leaving()];
  app.route = route;
  remember(route);
}

export function report(error: unknown): void {
  app.error = error as BackendError;
}

let toastId = 0;
export function toast(message: string): void {
  const id = ++toastId;
  app.toasts = [...app.toasts.slice(-2), { id, message }];
  setTimeout(() => (app.toasts = app.toasts.filter((t) => t.id !== id)), 3200);
}

export const confirmDialog = (options: Omit<Dialog, 'done' | 'value'>): Promise<boolean> =>
  new Promise((resolve) => (app.dialog = { ...options, done: (result) => resolve(result !== null) }));

export const promptDialog = (options: Omit<Dialog, 'done'>): Promise<string | null> =>
  new Promise((resolve) => (app.dialog = { value: '', ...options, done: resolve }));

let playlistRequest = 0;
/** Spotify's mixes. A failure leaves what was there: the list is an extra. */
async function loadMixes(): Promise<void> {
  try {
    app.mixes = await backend.getMixes();
  } catch {
    app.mixes ??= [];
  }
}

export async function loadPlaylists(): Promise<void> {
  const id = ++playlistRequest;
  void loadMixes();
  try {
    const all = new Map<Uri, Playlist>();
    // Step by what was asked: a page can come back short of the rows it covers.
    for (let offset = 0; ; offset += 50) {
      const page = await backend.getPlaylists(offset, 50);
      if (id !== playlistRequest) return;
      for (const playlist of page.items) all.set(playlist.uri, playlist);
      // On the first load, show each page as it lands.
      if (app.playlists === null || app.playlists.length < all.size) app.playlists = [...all.values()];
      if (offset + 50 >= page.total) break;
    }
    app.playlists = [...all.values()];
    app.playlistsError = null;
  } catch (error) {
    if (id !== playlistRequest) return;
    app.playlistsError = error as BackendError;
    app.playlists ??= [];
  }
}

/** Playback position now, interpolated from the last update. */
export function positionAt(position: PositionUpdate, now: number = Date.now()): number {
  return position.positionMs + (position.playing ? Math.max(0, now - position.sentAtMs) : 0);
}

/** Subscribes, then loads the first snapshot. */
export async function start(): Promise<void> {
  // Changes that arrive before the first snapshot are replayed on top of it.
  const early: ((snapshot: Snapshot) => void)[] = [];
  const patch = (change: (snapshot: Snapshot) => void) => {
    if (app.snapshot) change(app.snapshot);
    else early.push(change);
  };
  const set = <K extends keyof Snapshot>(key: K, value: Snapshot[K]) => patch((s) => (s[key] = value));
  backend.on('auth', (v) => {
    // Another account's likes, lists and pages must not linger.
    if (v.state !== 'signedIn') {
      playlistRequest++;
      app.playlists = null;
      app.playlistsError = null;
      app.likes = {};
      app.past = [];
      app.future = [];
      app.query = '';
      app.devices = [];
      app.menu = null;
      app.dialog?.done(null);
      app.dialog = null;
      if (app.snapshot?.auth.state === 'signedIn') app.route = { view: 'home', uri: null };
    }
    set('auth', v);
  });
  backend.on('connection', (v) => {
    set('connection', v);
    // The banner promises the library comes back.
    // Saved mixes are read over the session, so they need one.
    if (v.state === 'online') void (app.playlistsError ? loadPlaylists() : loadMixes());
  });
  backend.on('playback', (v) =>
    patch((s) => {
      // When the engine's own answer changes, it outranks a like made here.
      const before = s.playback.track;
      const now = v.track;
      if (now && now.liked !== null && (before?.uri !== now.uri || (before.liked !== null && before.liked !== now.liked))) {
        delete app.likes[now.uri];
      }
      s.playback = v;
    }),
  );
  backend.on('position', (v) => patch((s) => (s.playback.position = v)));
  backend.on('queue', (v) => set('queue', v));
  backend.on('lyrics', (v) => set('lyrics', v));
  backend.on('settings', (v) => set('settings', v));
  backend.on('devices', (v) => (app.devices = v));
  backend.on('libraryChanged', (change) => {
    app.revisions[change.kind]++;
    app.libraryRevision++;
  });
  backend.on('error', report);
  try {
    app.snapshot = await backend.getSnapshot();
    for (const change of early.splice(0)) change(app.snapshot);
    // Without an explicit ?view= (the real app), reopen the last view.
    if (!new URLSearchParams(window.location.search).has('view')) app.route = { ...app.snapshot.settings.lastView };
  } catch (error) {
    report(error);
  }
}
