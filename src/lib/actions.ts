// Everything the user can do to the library, with its feedback. Failures go to
// the error banner; successes that change nothing visible get a toast.
import { app, backend, confirmDialog, loadPlaylists, navigate, promptDialog, report, toast, type MenuItem } from './app.svelte';
import type { Album, Artist, PlayRequest, Playlist, RepeatMode, ShuffleMode, Track, Uri } from './backend/types';
import { count } from './format';

const attempt = async (work: () => Promise<unknown>, done?: string): Promise<boolean> => {
  try {
    await work();
    if (done) toast(done);
    return true;
  } catch (error) {
    report(error);
    return false;
  }
};

const request = (patch: Partial<PlayRequest>): PlayRequest => ({
  contextUri: null, uris: null, offsetUri: null, offsetIndex: null, positionMs: null, ...patch,
});

export const playContext = (contextUri: Uri, offsetUri: Uri | null = null, offsetIndex: number | null = null) =>
  attempt(() => backend.play(request({ contextUri, offsetUri, offsetIndex })));

/**
 * The URI to start a list at, beside its index. A later copy of a repeated song
 * goes by index alone: the URI would find the first copy.
 */
export function offsetUriAt(uris: (Uri | undefined)[], index: number): Uri | null {
  const uri = uris[index];
  return uri && uris.indexOf(uri) === index ? uri : null;
}

export const playUris = (uris: Uri[], offsetIndex = 0) =>
  attempt(() => backend.play(request({ uris, offsetUri: offsetUriAt(uris, offsetIndex), offsetIndex })));

export const shuffleContext = (contextUri: Uri) =>
  attempt(async () => {
    await backend.setShuffle('on');
    await backend.play(request({ contextUri }));
  });

export const nextShuffle: Record<ShuffleMode, ShuffleMode> = { off: 'on', on: 'smart', smart: 'off' };
export const nextRepeat: Record<RepeatMode, RepeatMode> = { off: 'context', context: 'track', track: 'off' };

// The level to return to, shared by the speaker button and the M key.
let unmuted = 50;
export function muteTarget(volume: number): number {
  if (volume === 0) return unmuted;
  unmuted = volume;
  return 0;
}

export const addToQueue = (track: Track) => attempt(() => backend.addToQueue(track.uri), `Added “${track.title}” to queue`);

export const isLiked = (track: Track): boolean => app.likes[track.uri] ?? track.liked ?? false;

export async function toggleLike(track: Track): Promise<void> {
  if (!actionable(track.uri)) return;
  const liked = !isLiked(track);
  app.likes[track.uri] = liked;
  const ok = await attempt(() => backend.setLiked(track.uri, liked), liked ? 'Added to Liked Songs' : 'Removed from Liked Songs');
  if (!ok) app.likes[track.uri] = !liked;
}

export const addToPlaylist = (playlist: Playlist, tracks: Track[]) =>
  attempt(async () => {
    await backend.addToPlaylist(playlist.uri, tracks.map((t) => t.uri));
    void loadPlaylists();
  }, `Added to ${playlist.name}`);

export async function removeFromPlaylist(playlist: Playlist, track: Track): Promise<void> {
  if (!actionable(track.uri)) return;
  const ok = await confirmDialog({
    title: 'Remove from playlist?',
    body: `“${track.title}” will be removed from ${playlist.name}, including any duplicates.`,
    confirmLabel: 'Remove',
    danger: true,
  });
  if (!ok) return;
  await attempt(async () => {
    await backend.removeFromPlaylist(playlist.uri, [track.uri]);
    void loadPlaylists();
  }, `Removed from ${playlist.name}`);
}

export const reorder = (uri: Uri, from: number, to: number) => attempt(() => backend.reorderPlaylist(uri, from, to));

export async function createPlaylist(tracks: Track[] = []): Promise<void> {
  const name = (await promptDialog({ title: 'New playlist', confirmLabel: 'Create' }))?.trim();
  if (!name) return;
  await attempt(async () => {
    const playlist = await backend.createPlaylist(name);
    if (tracks.length) await backend.addToPlaylist(playlist.uri, tracks.map((t) => t.uri));
    void loadPlaylists();
    if (!tracks.length) navigate('playlist', playlist.uri);
  }, tracks.length ? `Created ${name} with ${count(tracks.length, 'song')}` : `Created ${name}`);
}

export async function renamePlaylist(playlist: Playlist): Promise<void> {
  const name = (await promptDialog({ title: 'Rename playlist', confirmLabel: 'Rename', value: playlist.name }))?.trim();
  if (!name || name === playlist.name) return;
  await attempt(() => backend.renamePlaylist(playlist.uri, name), `Renamed to ${name}`);
}

export async function deletePlaylist(playlist: Playlist): Promise<void> {
  const ok = await confirmDialog({
    title: `Delete ${playlist.name}?`,
    body: 'This removes the playlist from your library.',
    confirmLabel: 'Delete',
    danger: true,
  });
  if (!ok) return;
  const done = await attempt(() => backend.deletePlaylist(playlist.uri), `Deleted ${playlist.name}`);
  if (!done) return;
  if (app.route.uri === playlist.uri) navigate('home');
  // Back and forward must not lead to a page that no longer exists.
  app.past = app.past.filter((r) => r.uri !== playlist.uri);
  app.future = app.future.filter((r) => r.uri !== playlist.uri);
}

export const pinPlaylist = (playlist: Playlist, pinned: boolean) =>
  attempt(() => backend.setPinned('playlist', playlist.uri, pinned), pinned ? `Pinned ${playlist.name}` : `Unpinned ${playlist.name}`);

export const followPlaylist = (playlist: Playlist, followed: boolean) =>
  attempt(() => backend.setPlaylistFollowed(playlist.uri, followed), followed ? 'Added to your library' : 'Removed from your library');

export const saveAlbum = (album: Album, saved: boolean) =>
  attempt(() => backend.setAlbumSaved(album.uri, saved), saved ? 'Saved to your albums' : 'Removed from your albums');

export const followArtist = (artist: Artist, followed: boolean) =>
  attempt(() => backend.setArtistFollowed(artist.uri, followed), followed ? `Following ${artist.name}` : `Unfollowed ${artist.name}`);

// ---------------------------------------------------------------------------
// Context menus

export function openMenu(event: MouseEvent | { clientX: number; clientY: number }, items: MenuItem[]): void {
  if (event instanceof MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
  }
  if (items.length) app.menu = { x: event.clientX, y: event.clientY, items };
}

/** Under (or above) a button, for keyboard and click alike. */
export function openMenuAt(element: Element, items: MenuItem[]): void {
  if (!items.length) return;
  const box = element.getBoundingClientRect();
  app.menu = { x: box.left, y: box.bottom + 4, items };
}

/** Local files, ads and unreadable rows have nothing to like, add or remove. */
export const actionable = (uri: Uri): boolean => uri !== '' && uri !== 'spotify:unknown' && !uri.startsWith('spotify:local:');

/** The playlists a song can go into: new, then each of your own. */
export const playlistChoices = (track: Track): MenuItem[] => [
  { label: 'New playlist…', icon: 'plus', run: () => void createPlaylist([track]) },
  ...(app.playlists ?? []).filter((p) => p.editable).map((p) => ({ label: p.name, icon: 'list', run: () => void addToPlaylist(p, [track]) })),
];

/** The playlist picker, under `anchor` or else near the top middle of the window. */
export function choosePlaylist(track: Track, anchor?: Element | null): void {
  if (!actionable(track.uri)) return;
  if (anchor) openMenuAt(anchor, playlistChoices(track));
  else openMenu({ clientX: window.innerWidth / 2 - 100, clientY: window.innerHeight / 4 }, playlistChoices(track));
}

export function trackMenu(track: Track, play: () => void, playlist: Playlist | null = null): MenuItem[] {
  if (!actionable(track.uri)) return [];
  const liked = isLiked(track);
  const items: MenuItem[] = [
    { label: 'Play', icon: 'play', run: play, disabled: !track.playable },
    { label: 'Add to queue', icon: 'queue', run: () => void addToQueue(track), disabled: !track.playable },
    { label: 'Add to playlist', icon: 'plus', submenu: () => playlistChoices(track) },
    { label: liked ? 'Remove from Liked Songs' : 'Add to Liked Songs', icon: liked ? 'heart-fill' : 'heart', run: () => void toggleLike(track) },
  ];
  if (playlist?.editable) {
    items.push({ label: 'Remove from this playlist', icon: 'trash', danger: true, run: () => void removeFromPlaylist(playlist, track) });
  }
  const artists: MenuItem = track.artists.length === 1
    ? { label: 'Go to artist', icon: 'person', run: () => navigate('artist', track.artists[0].uri), disabled: !track.artists[0].uri }
    : { label: 'Go to artist', icon: 'person', submenu: () => track.artists.map((a) => ({ label: a.name, icon: 'person', run: () => navigate('artist', a.uri), disabled: !a.uri })) };
  if (track.artists.length) items.push({ ...artists, separate: true });
  items.push({ label: 'Go to album', icon: 'disc', run: () => navigate('album', track.album.uri), disabled: !track.album.uri });
  return items;
}

export function playlistMenu(playlist: Playlist): MenuItem[] {
  const items: MenuItem[] = [
    { label: 'Play', icon: 'play', run: () => void playContext(playlist.uri) },
    { label: 'Shuffle play', icon: 'shuffle', run: () => void shuffleContext(playlist.uri) },
    { label: playlist.pinned ? 'Unpin' : 'Pin to sidebar', icon: 'pin', run: () => void pinPlaylist(playlist, !playlist.pinned) },
  ];
  if (playlist.editable) {
    items.push(
      { label: 'Rename…', icon: 'pencil', separate: true, run: () => void renamePlaylist(playlist) },
      { label: 'Delete…', icon: 'trash', danger: true, run: () => void deletePlaylist(playlist) },
    );
  } else {
    items.push({
      label: playlist.followed ? 'Remove from library' : 'Add to library', icon: playlist.followed ? 'trash' : 'plus', separate: true,
      run: () => void followPlaylist(playlist, !playlist.followed),
    });
  }
  return items;
}

export const albumMenu = (album: Album): MenuItem[] => [
  { label: 'Play', icon: 'play', run: () => void playContext(album.uri) },
  { label: 'Shuffle play', icon: 'shuffle', run: () => void shuffleContext(album.uri) },
  ...(album.saved === null ? [] : [{ label: album.saved ? 'Remove from your albums' : 'Save album', icon: album.saved ? 'trash' : 'plus', run: () => void saveAlbum(album, !album.saved) }]),
  ...(album.artists[0] ? [{ label: 'Go to artist', icon: 'person', separate: true, run: () => navigate('artist', album.artists[0].uri) }] : []),
];

export const artistMenu = (artist: Artist): MenuItem[] => [
  { label: 'Play', icon: 'play', run: () => void playContext(artist.uri) },
  ...(artist.followed === null ? [] : [{ label: artist.followed ? 'Unfollow' : 'Follow', icon: 'person', run: () => void followArtist(artist, !artist.followed) }]),
];
