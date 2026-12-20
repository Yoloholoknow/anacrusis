<!-- Greeting, quick ways back in, then shelves of the library. -->
<script lang="ts">
  import { app, backend, navigate } from '../app.svelte';
  import { albumMenu, artistMenu, openMenu, playContext, playlistMenu, playUris, trackMenu } from '../actions';
  import { LIKED_CONTEXT, type Album, type Artist, type Playlist, type Track } from '../backend/types';
  import { count, greeting, names } from '../format';
  import { resource } from '../resource.svelte';
  import Cover from '../ui/Cover.svelte';
  import Grid from '../ui/Grid.svelte';
  import Icon from '../ui/Icon.svelte';
  import MediaCard from '../ui/MediaCard.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';
  import TrackList from '../ui/TrackList.svelte';

  const home = resource(() => 'home', () => backend.getHome(), () => `${app.revisions.playlists} ${app.revisions.albums} ${app.revisions.artists}`);
  const data = $derived(home.data);
  const playlists = $derived(app.playlists ?? data?.playlists ?? []);
  const mixes = $derived(app.mixes ?? []);
  const recent = $derived([...new Map((data?.recentlyPlayed ?? []).map((t) => [t.uri, t])).values()]);
  const context = $derived(app.snapshot!.playback.contextUri);
  const nothing = $derived(
    data && !data.recentlyPlayed.length && !data.topTracks.length && !data.topArtists.length && !data.albums.length && !playlists.length && !mixes.length,
  );

  interface Tile { uri: string; name: string; cover: string | null; icon: string; open: () => void; playlist?: Playlist }
  const tiles = $derived<Tile[]>([
    { uri: LIKED_CONTEXT, name: 'Liked Songs', cover: null, icon: 'liked', open: () => navigate('liked') },
    ...[...playlists.filter((p) => p.pinned), ...playlists.filter((p) => !p.pinned)].slice(0, 7).map((p) => ({
      uri: p.uri, name: p.name, cover: p.coverUrl, icon: 'list', open: () => navigate('playlist', p.uri), playlist: p,
    })),
  ]);
</script>

<h1>{greeting()}</h1>

{#snippet song(track: Track, i: number)}
  <MediaCard
    title={track.title}
    sub={names(track.artists)}
    cover={track.coverUrl}
    current={app.snapshot!.playback.track?.uri === track.uri}
    open={() => playUris(recent.map((t) => t.uri), i)}
    play={() => playUris(recent.map((t) => t.uri), i)}
    menu={() => trackMenu(track, () => void playUris([track.uri]))}
  />
{/snippet}
{#snippet playlist(p: Playlist)}
  <MediaCard title={p.name} sub={count(p.trackCount, 'song')} cover={p.coverUrl} icon="list" current={context === p.uri}
    open={() => navigate('playlist', p.uri)} play={() => playContext(p.uri)} menu={() => playlistMenu(p)} />
{/snippet}
{#snippet mix(p: Playlist)}
  <MediaCard title={p.name} sub={p.description.replace(/<[^>]*>/g, '') || 'Made by Spotify'} cover={p.coverUrl} icon="list" current={context === p.uri}
    open={() => navigate('playlist', p.uri)} play={() => playContext(p.uri)} menu={() => playlistMenu(p)} />
{/snippet}
{#snippet album(a: Album)}
  <MediaCard title={a.name} sub={names(a.artists)} cover={a.coverUrl} current={context === a.uri}
    open={() => navigate('album', a.uri)} play={() => playContext(a.uri)} menu={() => albumMenu(a)} />
{/snippet}
{#snippet artist(a: Artist)}
  <MediaCard round title={a.name} sub="Artist" cover={a.coverUrl} icon="person" current={context === a.uri}
    open={() => navigate('artist', a.uri)} play={() => playContext(a.uri)} menu={() => artistMenu(a)} />
{/snippet}

{#if home.error}
  <Status error={home.error} retry={home.retry} />
{:else if !data}
  <Skeleton kind="cards" n={10} />
{:else if nothing}
  <Status icon="disc" title="Your library is empty" body="Search for something you like, then save it or add it to a playlist.">
    <button class="pill primary" onclick={() => app.searchFocus++}>Search</button>
  </Status>
{:else}
  <div class="tiles" data-testid="tiles">
    {#each tiles as tile (tile.uri)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="tile" oncontextmenu={(e) => tile.playlist && openMenu(e, playlistMenu(tile.playlist))}>
        <button class="open" onclick={tile.open} title={tile.name}>
          <span class="thumb"><Cover src={tile.cover} icon={tile.icon} /></span>
          <span class={['name', { current: context === tile.uri }]}>{tile.name}</span>
        </button>
        <button class="play-fab" aria-label="Play {tile.name}" onclick={() => playContext(tile.uri)}><Icon name="play" /></button>
      </div>
    {/each}
  </div>

  {#if mixes.length}
    <Grid title="Mixes" rows={2} items={mixes} card={mix} />
  {:else if app.mixes}
    <h2>Mixes</h2>
    <p class="hint">Play a Daily Mix or Discover Weekly on this device from another Spotify app once, or save it there, and it stays here.</p>
  {/if}
  {#if recent.length}<Grid title="Recently played" rows={1} items={recent} card={song} />{/if}
  {#if playlists.length}<Grid title="Your playlists" rows={1} items={playlists} card={playlist} more={() => navigate('playlist')} />{/if}
  {#if data.topTracks.length}
    <h2>On repeat</h2>
    <div class="top">
      <TrackList label="Top tracks, first half" tracks={data.topTracks.slice(0, 5)} header={false} showAlbum={false} play={(i) => playUris(data.topTracks.map((t) => t.uri), i)} />
      {#if data.topTracks.length > 5}
        <TrackList label="Top tracks, second half" tracks={data.topTracks.slice(5, 10)} header={false} showAlbum={false} play={(i) => playUris(data.topTracks.map((t) => t.uri), i + 5)} />
      {/if}
    </div>
  {/if}
  {#if data.topArtists.length}<Grid title="Top artists" rows={1} items={data.topArtists} card={artist} more={() => navigate('artist')} />{/if}
  {#if data.albums.length}<Grid title="Saved albums" rows={2} items={data.albums} card={album} more={() => navigate('album')} />{/if}
{/if}

<style>
  h1 {
    margin: var(--space-2) 0 var(--space-3);
    font-size: var(--text-xl);
  }
  .hint {
    margin: 0;
    color: var(--text-dim);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-2);
  }
  .tile {
    position: relative;
    display: flex;
    min-width: 0;
    border-radius: var(--radius-2);
    background: var(--hover);
  }
  .tile:hover {
    background: var(--selected);
  }
  .open {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
    padding: 0 var(--space-6) 0 0;
    border: 0;
    border-radius: inherit;
    background: none;
    text-align: left;
    font-weight: 600;
  }
  .thumb {
    width: 56px;
    flex: none;
  }
  .thumb :global(.cover) {
    border-radius: var(--radius-2) 0 0 var(--radius-2);
  }
  .name {
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    line-height: 1.25;
  }
  .current {
    color: var(--accent);
  }
  .tile .play-fab {
    position: absolute;
    top: 8px;
    right: var(--space-2);
    opacity: 0;
  }
  .tile:hover .play-fab,
  .tile .play-fab:focus-visible {
    opacity: 1;
  }
  .top {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-content: start;
    column-gap: var(--space-4);
  }
  @container (max-width: 820px) {
    .tiles {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @container (max-width: 900px) {
    .top {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
