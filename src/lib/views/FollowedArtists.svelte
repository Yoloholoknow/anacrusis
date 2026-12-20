<script lang="ts">
  import { app, backend, navigate } from '../app.svelte';
  import { artistMenu, playContext } from '../actions';
  import type { Artist } from '../backend/types';
  import { count } from '../format';
  import { everything } from '../pages';
  import { resource } from '../resource.svelte';
  import Grid from '../ui/Grid.svelte';
  import Icon from '../ui/Icon.svelte';
  import MediaCard from '../ui/MediaCard.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';

  const artists = resource(() => 'artists', () => everything((o, l) => backend.getFollowedArtists(o, l)), () => app.revisions.artists);
  let filter = $state('');
  const shown = $derived((artists.data ?? []).filter((a) => a.name.toLocaleLowerCase().includes(filter.trim().toLocaleLowerCase())));
</script>

{#snippet card(a: Artist)}
  <MediaCard round title={a.name} sub="Artist" cover={a.coverUrl} icon="person" current={app.snapshot!.playback.contextUri === a.uri}
    open={() => navigate('artist', a.uri)} play={() => playContext(a.uri)} menu={() => artistMenu(a)} />
{/snippet}

<div class="page-title">
  <h1>Artists</h1>
  {#if artists.data?.length}
    <span>{count(artists.data.length, 'followed artist')}</span>
    <label class="filter"><Icon name="search" size={14} /><input bind:value={filter} placeholder="Filter artists" aria-label="Filter artists" /></label>
  {/if}
</div>
{#if artists.error}
  <Status error={artists.error} retry={artists.retry} />
{:else if !artists.data}
  <Skeleton kind="cards" />
{:else if !artists.data.length}
  <Status icon="person" title="No followed artists" body="Open an artist and press Follow to keep them here." />
{:else if !shown.length}
  <Status compact icon="search" title="No matches" body={`Nothing matches “${filter}”.`} />
{:else}
  <Grid items={shown} {card} min={208} />
{/if}
