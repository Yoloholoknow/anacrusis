// The same fixtures are read by src-tauri/tests/contract.rs.
import { describe, expect, it } from 'vitest';
import * as s from '../src/lib/backend/schema';

const files = import.meta.glob('../fixtures/contract/*.json', { eager: true, import: 'default' });
const fixture = (name: string): unknown => files[`../fixtures/contract/${name}.json`];

const cases: Record<string, s.Check<unknown>> = {
  auth: s.authStatus,
  connection: s.connectionStatus,
  playback: s.playbackState,
  position: s.positionUpdate,
  queue: s.queue,
  devices: s.list(s.device),
  home: s.homeData,
  pages: s.obj({ tracks: s.page(s.track), albums: s.page(s.album), artists: s.page(s.artist), playlists: s.page(s.playlist) }),
  details: s.obj({ playlist: s.playlistDetail, album: s.albumDetail, artist: s.artistDetail }),
  search: s.searchResults,
  lyrics: s.list(s.lyricsState),
  settings: s.settings,
  snapshot: s.snapshot,
  events: s.obj({ libraryChanged: s.list(s.libraryChange), error: s.backendError }),
  play_request: s.list(s.playRequest),
};

describe('contract fixtures', () => {
  it.each(Object.entries(cases))('%s matches the TypeScript types', (name, check) => {
    expect(s.errors(check, fixture(name))).toEqual([]);
  });

  it('every fixture file has a check', () => {
    const names = Object.keys(files).map((p) => p.split('/').pop()!.replace('.json', ''));
    expect(names.sort()).toEqual([...Object.keys(cases), 'commands', 'settings_patch'].sort());
  });

  it('the checker rejects missing, extra and mistyped fields', () => {
    const good = fixture('position') as Record<string, unknown>;
    expect(s.errors(s.positionUpdate, { ...good, extra: 1 })).toHaveLength(1);
    expect(s.errors(s.positionUpdate, { ...good, playing: 'yes' })).toHaveLength(1);
    expect(s.errors(s.positionUpdate, { positionMs: 1, playing: true })).toHaveLength(1);
  });
});
