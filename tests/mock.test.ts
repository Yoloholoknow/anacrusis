import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import commands from '../fixtures/contract/commands.json';
import { createBackend } from '../src/lib/backend';
import { createMockBackend, type MockBackend } from '../src/lib/backend/mock';
import * as s from '../src/lib/backend/schema';
import { SCENARIOS, parseParams, type Scenario } from '../src/lib/params';

let open: MockBackend[] = [];
const mock = (query = ''): MockBackend => {
  const backend = createMockBackend(parseParams(query));
  open.push(backend);
  return backend;
};
const run = async <T>(p: Promise<T>): Promise<T> => {
  await vi.advanceTimersByTimeAsync(500);
  return p;
};

beforeEach(() => vi.useFakeTimers({ now: 1_797_724_800_000 }));
afterEach(() => {
  open.forEach((b) => b.dispose());
  open = [];
  vi.useRealTimers();
});

describe('mock backend', () => {
  it('implements every contract command', () => {
    const backend = mock() as unknown as Record<string, unknown>;
    for (const name of Object.keys(commands)) expect(typeof backend[name], name).toBe('function');
  });

  it.each(SCENARIOS.filter((x) => !['loading', 'error', 'offline', 'noClientId', 'signedOut'].includes(x)))(
    'scenario %s returns data that matches the contract',
    async (scenario: Scenario) => {
      const b = mock(`?scenario=${scenario}`);
      const check = async <T>(c: s.Check<unknown>, p: Promise<T>) => {
        const value = await run(p);
        expect(s.errors(c, value)).toEqual([]);
        return value;
      };
      await check(s.snapshot, b.getSnapshot());
      await check(s.homeData, b.getHome());
      await check(s.page(s.track), b.getLikedTracks(0, 50));
      await check(s.page(s.album), b.getSavedAlbums(0, 50));
      await check(s.page(s.artist), b.getFollowedArtists(0, 50));
      const playlists = await check(s.page(s.playlist), b.getPlaylists(0, 50));
      await check(s.searchResults, b.search('a'));
      await check(s.list(s.device), b.getDevices());
      await check(s.queue, b.getQueue());
      await check(s.lyricsState, b.getLyrics());
      if (scenario === 'empty') return;
      await check(s.playlistDetail, b.getPlaylist((playlists as { items: { uri: string }[] }).items[0].uri));
      const home = (await run(b.getHome()));
      await check(s.albumDetail, b.getAlbum(home.albums[0].uri));
      await check(s.artistDetail, b.getArtist(home.topArtists[0].uri));
    },
  );

  it('plays: the position advances, pauses and seeks', async () => {
    const b = mock('?t=5000');
    const seen: number[] = [];
    b.on('position', (p) => seen.push(p.positionMs));
    await vi.advanceTimersByTimeAsync(3000);
    expect(seen.length).toBeGreaterThanOrEqual(3);
    expect(seen.at(-1)).toBeGreaterThanOrEqual(7000);
    await run(b.pause());
    const paused = (await run(b.getSnapshot())).playback.position;
    await vi.advanceTimersByTimeAsync(5000);
    expect((await run(b.getSnapshot())).playback.position.positionMs).toBe(paused.positionMs);
    await run(b.seek(60_000));
    expect((await run(b.getSnapshot())).playback.position.positionMs).toBe(60_000);
  });

  it('lists at most 20 upcoming songs, as Spotify does', async () => {
    const b = mock();
    expect((await run(b.getQueue())).items.length).toBe(20);
  });

  it('shows lyrics as loading on a track change, then answers, as the engine does', async () => {
    const b = mock();
    await run(b.getSnapshot());
    const seen: string[] = [];
    b.on('lyrics', (l) => seen.push(`${l.trackUri} ${l.lyrics.kind}`));
    await run(b.next());
    await vi.advanceTimersByTimeAsync(1000);
    const uri = (await run(b.getSnapshot())).playback.track!.uri;
    expect(seen).toEqual([`${uri} loading`, `${uri} synced`]);
  });

  it('moves to the next track when one ends', async () => {
    const b = mock();
    const first = (await run(b.getSnapshot())).playback.track!;
    await run(b.seek(first.durationMs - 200));
    await vi.advanceTimersByTimeAsync(2000);
    expect((await run(b.getSnapshot())).playback.track!.uri).not.toBe(first.uri);
  });

  it('applies mutations and announces them', async () => {
    const b = mock();
    const changes: string[] = [];
    b.on('libraryChanged', (c) => changes.push(c.kind));
    const created = await run(b.createPlaylist('Road'));
    const liked = (await run(b.getLikedTracks(0, 3))).items.map((t) => t.uri);
    await run(b.addToPlaylist(created.uri, liked));
    await run(b.reorderPlaylist(created.uri, 0, 2));
    const tracks = (await run(b.getPlaylistTracks(created.uri, 0, 50))).items.map((t) => t.uri);
    expect(tracks).toEqual([liked[1], liked[2], liked[0]]);
    await run(b.setLiked(liked[0], false));
    expect((await run(b.getLikedTracks(0, 50))).items.map((t) => t.uri)).not.toContain(liked[0]);
    await run(b.setPinned('playlist', created.uri, true));
    expect((await run(b.getSettings())).pinnedPlaylists).toContain(created.uri);
    expect(changes).toContain('playlists');
    expect(changes).toContain('liked');
  });

  it('keeps the queue straight across queued tracks, previous and shuffle', async () => {
    const b = mock();
    const before = (await run(b.getQueue())).items.map((t) => t.uri);
    const [x, y, z] = (await run(b.getHome())).topTracks.map((t) => t.uri);
    const items = async () => (await run(b.getQueue())).items.map((t) => t.uri);
    await run(b.addToQueue(x));
    await run(b.addToQueue(y));
    await run(b.next());
    await run(b.setShuffle('off'));
    expect(await items()).toEqual([y, ...before].slice(0, 20)); // the context resumes, not restarts
    await run(b.previous());
    await run(b.addToQueue(z));
    expect((await items()).slice(0, 4)).toEqual([x, y, z, before[0]]);
  });

  it('next at the end of the queue adds nothing to history', async () => {
    const b = mock();
    const uri = (await run(b.getHome())).topTracks[0].uri;
    await run(b.play({ contextUri: null, uris: [uri], offsetUri: null, offsetIndex: null, positionMs: null }));
    await run(b.next());
    await run(b.previous());
    expect((await run(b.getQueue())).items).toEqual([]);
  });

  it('a failed play changes nothing, and new playlists never reuse a URI', async () => {
    const b = mock();
    const first = await run(b.createPlaylist('A'));
    const before = (await run(b.getSnapshot())).playback.contextUri;
    const play = b.play({ contextUri: first.uri, uris: null, offsetUri: null, offsetIndex: null, positionMs: null });
    expect(await run(play.catch((e: { code: string }) => e.code))).toBe('notFound');
    expect((await run(b.getSnapshot())).playback.contextUri).toBe(before);
    await run(b.deletePlaylist('spotify:playlist:p1'));
    expect((await run(b.createPlaylist('B'))).uri).not.toBe(first.uri);
  });

  it('pages a large library', async () => {
    const page = await run(mock('?scenario=large').getLikedTracks(5000, 100));
    expect(page.total).toBe(10_000);
    expect(page.items).toHaveLength(100);
  });

  it('serves the lyrics each scenario names, word-timed by default', async () => {
    const kind = async (scenario: string) => (await run(mock(`?scenario=${scenario}`).getLyrics())).lyrics;
    expect(await kind('default')).toMatchObject({ kind: 'synced', wordSynced: true });
    expect(await kind('lineLyrics')).toMatchObject({ kind: 'synced', wordSynced: false });
    expect(await kind('plainLyrics')).toMatchObject({ kind: 'plain' });
    expect(await kind('instrumental')).toMatchObject({ kind: 'instrumental' });
    expect(await kind('noLyrics')).toMatchObject({ kind: 'notFound' });
    const cjk = await run(mock('?scenario=cjk').getLyrics());
    expect(cjk.romanizable).toBe(true);
  });

  it('word timings concatenate to the line text and stay ordered', async () => {
    for (const scenario of ['default', 'cjk']) {
      const { lyrics } = await run(mock(`?scenario=${scenario}`).getLyrics());
      if (lyrics.kind !== 'synced') throw new Error('expected synced');
      for (const line of lyrics.lines) {
        expect(line.words.map((w) => w.text).join('')).toBe(line.text);
        line.words.forEach((w, i) => {
          expect(w.end).toBeGreaterThan(w.start);
          if (i) expect(w.start).toBeGreaterThanOrEqual(line.words[i - 1].end - 1e-9);
        });
      }
    }
  });

  it('fails the way each broken scenario should', async () => {
    const code = async (p: Promise<unknown>) => {
      const failed = p.then(() => 'ok', (e: { code: string }) => e.code);
      return run(failed);
    };
    expect(await code(mock('?scenario=offline').getHome())).toBe('offline');
    expect(await code(mock('?scenario=error').getHome())).toBe('internal');
    expect(await code(mock('?scenario=signedOut').getHome())).toBe('notSignedIn');
    expect(await code(mock('?scenario=noClientId').signIn())).toBe('noClientId');
    let settled = false;
    void mock('?scenario=loading').getHome().finally(() => (settled = true));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(settled).toBe(false);
  });

  it('signs in from the signed-out scenario', async () => {
    const b = mock('?scenario=signedOut');
    const changes: string[] = [];
    b.on('libraryChanged', (c) => changes.push(c.kind));
    await run(b.signIn());
    expect(changes).toContain('playlists');
    expect((await run(b.getAuthStatus())).state).toBe('signedIn');
  });
});

describe('params and backend selection', () => {
  it('reads view, position, pause and scenario, ignoring junk', () => {
    expect(parseParams('?view=lyrics&t=1500&paused=1&scenario=cjk&uri=spotify:album:x')).toEqual({
      view: 'lyrics', uri: 'spotify:album:x', t: 1500, paused: true, scenario: 'cjk', clip: null,
    });
    expect(parseParams('?view=nope&t=-4&scenario=zzz')).toEqual({
      view: 'home', uri: null, t: null, paused: false, scenario: 'default', clip: null,
    });
    // A stand-in clip can only be a path on this origin.
    expect(parseParams('?clip=/a.jpg').clip).toBe('/a.jpg');
    expect(parseParams('?clip=https://example.com/a.mp4').clip).toBeNull();
  });

  it('never picks sample data inside Tauri, whatever the URL says', () => {
    const inside = createBackend({ __TAURI_INTERNALS__: {} }, '?scenario=large');
    expect(inside.kind).toBe('tauri');
    const outside = createBackend({}, '');
    expect(outside.kind).toBe('mock');
    (outside as MockBackend).dispose();
  });
});
