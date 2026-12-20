<script lang="ts">
  import { untrack } from 'svelte';
  import { app, backend, navigate } from '../app.svelte';
  import { albumMenu, followArtist, playContext, playUris, shuffleContext } from '../actions';
  import type { Album, Uri } from '../backend/types';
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

  const loaded = resource(() => `artist ${id}`, () => backend.getArtist(id), () => `${app.revisions.artists} ${app.revisions.albums}`);
  const artist = $derived(loaded.data?.artist);
  const top = $derived(loaded.data?.topTracks ?? []);
  const albums = $derived(loaded.data?.albums ?? []);
</script>

{#snippet card(a: Album)}
  <MediaCard title={a.name} sub={a.year ? String(a.year) : 'Album'} cover={a.coverUrl}
    open={() => navigate('album', a.uri)} play={() => playContext(a.uri)} menu={() => albumMenu(a)} />
{/snippet}

{#if loaded.error}
  <Status error={loaded.error} retry={loaded.retry} />
{:else if !artist}
  <Skeleton kind="page" />
{:else}
  <Hero round cover={artist.coverUrl} icon="person" kind="Artist" title={artist.name}>
    {#snippet meta()}{loaded.data!.genres.join(' · ')}{/snippet}
    {#snippet actions()}
      <button class="play-fab big" aria-label="Play {artist.name}" onclick={() => playContext(id)}><Icon name="play" size={24} /></button>
      <button class="pill" onclick={() => shuffleContext(id)}><Icon name="shuffle" />Shuffle</button>
      {#if artist.followed !== null}
        <button class="pill" aria-pressed={artist.followed} onclick={() => followArtist(artist, !artist.followed)}>{artist.followed ? 'Following' : 'Follow'}</button>
      {/if}
    {/snippet}
  </Hero>
  {#if top.length}
    <h2>Popular</h2>
    <TrackList label="Popular songs by {artist.name}" tracks={top} play={(i) => playUris(top.map((t) => t.uri), i)} />
  {/if}
  {#if albums.length}<Grid title="Albums" items={albums} {card} />{/if}
  {#if !top.length && !albums.length}
    <Status icon="person" title="Nothing to show" body="Spotify did not share any songs or albums for this artist." />
  {/if}
{/if}
