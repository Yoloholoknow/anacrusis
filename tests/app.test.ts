// The store's reactions to engine events the mock never sends.
import { beforeEach, describe, expect, it, vi } from 'vitest';

const handlers = new Map<string, (payload: unknown) => void>();
const getPlaylists = vi.fn();
const track = (liked: boolean | null, uri = 'spotify:track:a') => ({ track: { uri, liked } });

vi.mock('../src/lib/backend', () => ({
  createBackend: () => ({
    on: (event: string, handler: (payload: unknown) => void) => handlers.set(event, handler),
    getPlaylists,
    updateSettings: () => Promise.resolve(),
    getSnapshot: () =>
      Promise.resolve({
        auth: { state: 'signedIn' },
        playback: track(true),
        settings: { lastView: { view: 'home', uri: null } },
      }),
  }),
}));
vi.stubGlobal('window', { location: { search: '' } });
vi.stubGlobal('document', { querySelector: () => null });

const { app, loadPlaylists, navigate, start } = await import('../src/lib/app.svelte');
const emit = (event: string, payload: unknown) => handlers.get(event)!(payload);
const page = { items: [{ uri: 'spotify:playlist:x' }], offset: 0, limit: 50, total: 1 };

beforeEach(async () => {
  getPlaylists.mockReset().mockResolvedValue(page);
  app.likes = {};
  app.playlists = null;
  app.playlistsError = null;
  await start();
});

describe('store', () => {
  it('lets the engine overrule a like changed elsewhere', () => {
    app.likes['spotify:track:a'] = true;
    emit('playback', track(true));
    expect(app.likes['spotify:track:a']).toBe(true);
    emit('playback', track(false));
    expect(app.likes['spotify:track:a']).toBeUndefined();
  });

  it('keeps a fresh like while the engine is still looking it up', () => {
    emit('playback', track(null, 'spotify:track:b'));
    app.likes['spotify:track:b'] = true;
    emit('playback', track(false, 'spotify:track:b'));
    expect(app.likes['spotify:track:b']).toBe(true);
  });

  it('loads playlists again once the connection is back', async () => {
    getPlaylists.mockRejectedValueOnce({ code: 'offline', message: 'No internet connection' });
    await loadPlaylists();
    expect(app.playlists).toEqual([]);
    emit('connection', { state: 'online', message: null });
    await vi.waitFor(() => expect(app.playlists).toHaveLength(1));
    expect(app.playlistsError).toBeNull();
  });

  it('forgets the account on sign-out, including a load still in flight', async () => {
    let answer!: (value: typeof page) => void;
    getPlaylists.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const loading = loadPlaylists();
    navigate('playlist', 'spotify:playlist:x');
    emit('auth', { state: 'signedOut' });
    answer(page);
    await loading;
    expect(app.playlists).toBeNull();
    expect(app.route).toEqual({ view: 'home', uri: null });
    expect(app.past).toEqual([]);
  });
});

describe('rows the engine cannot name', () => {
  // A local file in a playlist: listed so reorder positions match, but has no URI.
  const local = { uri: '', title: 'Unavailable', artists: [], album: { uri: '', name: '' }, playable: false, liked: null };

  it('offers no actions that would send an empty URI', async () => {
    const { trackMenu } = await import('../src/lib/actions');
    expect(trackMenu(local as never, () => {})).toEqual([]);
  });
});

it('offers nothing for a local file', async () => {
  const { actionable, offsetUriAt } = await import('../src/lib/actions');
  expect(actionable('spotify:local:a:b:c:1')).toBe(false);
  expect(actionable('spotify:track:a')).toBe(true);
  // A later copy of a song starts by index; its URI would find the first.
  expect([0, 1, 2].map((i) => offsetUriAt(['a', 'b', 'a'], i))).toEqual(['a', 'b', null]);
});

it('keeps paging past a short page, without listing anything twice', async () => {
  const { everything } = await import('../src/lib/pages');
  const rows = (offset: number) => (offset ? [{ uri: 'b' }, { uri: 'c' }] : [{ uri: 'a' }, { uri: 'b' }]);
  const asked: number[] = [];
  getPlaylists.mockImplementation((offset: number, limit: number) => {
    asked.push(offset);
    return Promise.resolve({ items: rows(offset), offset, limit, total: 60 });
  });
  await loadPlaylists();
  expect(asked).toEqual([0, 50]);
  expect(app.playlists!.map((p) => p.uri)).toEqual(['a', 'b', 'c']);
  expect((await everything(getPlaylists)).length).toBe(3);
});
