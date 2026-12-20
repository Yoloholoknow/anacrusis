<script lang="ts">
  import { untrack } from 'svelte';
  import { app, backend, navigate } from '../app.svelte';
  import { albumMenu, openMenuAt, offsetUriAt, playContext, saveAlbum, shuffleContext } from '../actions';
  import type { Album, Uri } from '../backend/types';
  import { count, duration } from '../format';
  import { resource } from '../resource.svelte';
  import Grid from '../ui/Grid.svelte';
  import Hero from '../ui/Hero.svelte';
  import Icon from '../ui/Icon.svelte';
  import MediaCard from '../ui/MediaCard.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';
  import TrackList from '../ui/TrackList.svelte';

  let { uri }: { uri: Uri } = $props();
  const id = untrack(() => uri);

  const loaded = resource(() => `album ${id}`, () => backend.getAlbum(id), () => app.revisions.albums);
  const album = $derived(loaded.data?.album);
  const tracks = $derived(loaded.data?.tracks ?? []);
  // Something below a short track list: the rest of this artist's records.
  const artistUri = $derived(album?.artists[0]?.uri ?? '');
  const artist = resource(
    () => `more ${id}`,
    async () => (artistUri ? backend.getArtist(artistUri).catch(() => null) : null),
    () => `${artistUri} ${app.revisions.albums}`,
  );
  const others = $derived((artist.data?.albums ?? []).filter((a) => a.uri !== id));
</script>

{#snippet card(a: Album)}
  <MediaCard title={a.name} sub={a.year ? String(a.year) : 'Album'} cover={a.coverUrl}
    open={() => navigate('album', a.uri)} play={() => playContext(a.uri)} menu={() => albumMenu(a)} />
{/snippet}

{#if loaded.error}
  <Status error={loaded.error} retry={loaded.retry} />
{:else if !album}
  <Skeleton kind="page" />
{:else}
  <Hero cover={album.coverUrl} kind="Album" title={album.name}>
    {#snippet meta()}
      {#each album.artists as a, i (i)}{i ? ', ' : ''}<button class="artist" onclick={() => navigate('artist', a.uri)}>{a.name}</button>{/each}
      · {album.year ? `${album.year} · ` : ''}{count(tracks.length, 'song')} · {duration(tracks.reduce((n, t) => n + t.durationMs, 0))}
    {/snippet}
    {#snippet actions()}
      <button class="play-fab big" aria-label="Play {album.name}" disabled={!tracks.length} onclick={() => playContext(id)}><Icon name="play" size={24} /></button>
      <button class="pill" disabled={!tracks.length} onclick={() => shuffleContext(id)}><Icon name="shuffle" />Shuffle</button>
      {#if album.saved !== null}
        <button class={['pill', 'save', { saved: album.saved }]} aria-pressed={album.saved} onclick={() => saveAlbum(album, !album.saved)}>
          <Icon name={album.saved ? 'check' : 'plus'} />{album.saved ? 'Saved' : 'Save'}
        </button>
      {/if}
      <button class="icon" aria-label="Album options" title="Album options" onclick={(e) => openMenuAt(e.currentTarget, albumMenu(album))}><Icon name="more" /></button>
    {/snippet}
  </Hero>
  {#if tracks.length}
    <TrackList label={album.name} {tracks} contextUri={id} showAlbum={false} showArt={false} play={(i) => playContext(id, offsetUriAt(tracks.map((t) => t.uri), i), i)} />
  {:else}
    <Status icon="disc" title="No songs" body="This album has no songs available." />
  {/if}
  {#if others.length}<Grid title="More by {artist.data!.artist.name}" rows={1} items={others} {card} />{/if}
{/if}

<style>
  .artist {
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    font-weight: 600;
  }
  .artist:hover {
    text-decoration: underline;
  }
  .save.saved {
    color: var(--accent);
  }
</style>
