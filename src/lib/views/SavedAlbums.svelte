<script lang="ts">
  import { app, backend, navigate } from '../app.svelte';
  import { albumMenu, playContext } from '../actions';
  import type { Album } from '../backend/types';
  import { count, names } from '../format';
  import { resource } from '../resource.svelte';
  import { everything } from '../pages';
  import Grid from '../ui/Grid.svelte';
  import Icon from '../ui/Icon.svelte';
  import MediaCard from '../ui/MediaCard.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';

  const albums = resource(() => 'albums', () => everything((o, l) => backend.getSavedAlbums(o, l)), () => app.revisions.albums);
  let filter = $state('');
  const shown = $derived((albums.data ?? []).filter((a) => `${a.name} ${names(a.artists)}`.toLocaleLowerCase().includes(filter.trim().toLocaleLowerCase())));
</script>

{#snippet card(a: Album)}
  <MediaCard title={a.name} sub={names(a.artists)} cover={a.coverUrl} current={app.snapshot!.playback.contextUri === a.uri}
    open={() => navigate('album', a.uri)} play={() => playContext(a.uri)} menu={() => albumMenu(a)} />
{/snippet}

<div class="page-title">
  <h1>Albums</h1>
  {#if albums.data?.length}
    <span>{count(albums.data.length, 'saved album')}</span>
    <label class="filter"><Icon name="search" size={14} /><input bind:value={filter} placeholder="Filter albums" aria-label="Filter albums" /></label>
  {/if}
</div>
{#if albums.error}
  <Status error={albums.error} retry={albums.retry} />
{:else if !albums.data}
  <Skeleton kind="cards" />
{:else if !albums.data.length}
  <Status icon="disc" title="No saved albums" body="Open an album and press Save to keep it here." />
{:else if !shown.length}
  <Status compact icon="search" title="No matches" body={`Nothing matches “${filter}”.`} />
{:else}
  <Grid items={shown} {card} min={208} />
{/if}
