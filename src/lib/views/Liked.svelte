<!-- Liked Songs: paged in as you scroll; filtering loads the rest. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { app, backend } from '../app.svelte';
  import { isLiked, offsetUriAt, playContext, shuffleContext } from '../actions';
  import { LIKED_CONTEXT } from '../backend/types';
  import { count } from '../format';
  import { matching } from '../match';
  import { paged } from '../resource.svelte';
  import Hero from '../ui/Hero.svelte';
  import Icon from '../ui/Icon.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';
  import TrackList from '../ui/TrackList.svelte';

  const liked = paged('liked', (offset, limit) => backend.getLikedTracks(offset, limit));
  let filter = $state('');
  let seen = app.revisions.liked;

  $effect(() => {
    const revision = app.revisions.liked;
    untrack(() => {
      if (revision !== seen) liked.refresh();
      else liked.ensure(0, 100);
      seen = revision;
    });
  });
  $effect(() => {
    if (filter.trim()) untrack(() => liked.ensure(0, Number.MAX_SAFE_INTEGER));
  });

  const indices = $derived(matching(liked.items, filter));
  const loadedAll = $derived(!liked.items.includes(undefined));
  const range = (from: number, to: number) => {
    if (!filter.trim()) liked.ensure(from, to);
  };
  const play = (i: number) => playContext(LIKED_CONTEXT, offsetUriAt(liked.items.map((t) => t?.uri), i), i);
  // An unliked row lingers until the reload; say what the heart already says.
  const gone = $derived(liked.items.filter((t) => t && !isLiked({ ...t, liked: true })).length);
</script>

<Hero cover={null} icon="liked" kind="Playlist" title="Liked Songs">
  {#snippet meta()}{liked.total === null ? ' ' : count(liked.total - gone, 'song')}{/snippet}
  {#snippet actions()}
    <button class="play-fab big" aria-label="Play Liked Songs" disabled={!liked.total} onclick={() => playContext(LIKED_CONTEXT)}><Icon name="play" size={24} /></button>
    <button class="pill" disabled={!liked.total} onclick={() => shuffleContext(LIKED_CONTEXT)}><Icon name="shuffle" />Shuffle</button>
  {/snippet}
  {#snippet aside()}
    {#if liked.total}
      <label class="filter"><Icon name="search" size={14} /><input bind:value={filter} placeholder="Filter songs" aria-label="Filter songs" /></label>
    {/if}
  {/snippet}
</Hero>

{#if liked.error}
  <Status error={liked.error} retry={liked.refresh} />
{:else if liked.total === null}
  <Skeleton />
{:else if !liked.total}
  <Status icon="heart" title="No liked songs yet" body="Tap the heart on any song and it lands here." />
{:else if indices && !indices.length}
  <Status compact icon="search" title={loadedAll ? 'No matches' : 'Searching…'} body={loadedAll ? `Nothing matches “${filter}”.` : 'Loading the rest of your songs.'} />
{:else}
  <TrackList label="Liked Songs" tracks={liked.items} {indices} contextUri={LIKED_CONTEXT} {play} onrange={range} />
{/if}
