<script lang="ts">
  import { untrack } from 'svelte';
  import { app, backend } from '../app.svelte';
  import { followPlaylist, openMenuAt, offsetUriAt, playContext, playlistMenu, shuffleContext } from '../actions';
  import type { Uri } from '../backend/types';
  import { count, duration } from '../format';
  import { matching } from '../match';
  import { paged, resource } from '../resource.svelte';
  import Hero from '../ui/Hero.svelte';
  import Icon from '../ui/Icon.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';
  import TrackList from '../ui/TrackList.svelte';

  let { uri }: { uri: Uri } = $props();
  const id = untrack(() => uri);

  // The header comes with the first page of tracks; later pages are asked for.
  const header = resource(() => `playlist ${id}`, () => backend.getPlaylist(id), () => `${app.revisions.playlist} ${app.revisions.playlists}`);
  const list = paged(`tracks ${id}`, (offset, limit) => backend.getPlaylistTracks(id, offset, limit));
  let seen = app.revisions.playlist;
  $effect(() => {
    const revision = app.revisions.playlist;
    untrack(() => {
      if (revision !== seen) list.refresh();
      else list.ensure(0, 100);
      seen = revision;
    });
  });

  let filter = $state('');
  $effect(() => {
    if (filter.trim()) untrack(() => list.ensure(0, Number.MAX_SAFE_INTEGER));
  });

  const listed = $derived(app.playlists?.find((p) => p.uri === id));
  const playlist = $derived(header.data && { ...header.data.playlist, pinned: listed?.pinned ?? header.data.playlist.pinned });
  const indices = $derived(matching(list.items, filter));
  const loadedAll = $derived(list.total !== null && !list.items.includes(undefined));
  const length = $derived(loadedAll ? list.items.reduce((n, t) => n + (t?.durationMs ?? 0), 0) : 0);
  const range = (from: number, to: number) => {
    if (!filter.trim()) list.ensure(from, to);
  };
  const play = (i: number) => playContext(id, offsetUriAt(list.items.map((t) => t?.uri), i), i);
</script>

{#if header.error}
  <Status error={header.error} retry={header.retry} />
{:else if !playlist}
  <Skeleton kind="page" />
{:else}
  <Hero cover={playlist.coverUrl} icon="list" kind="Playlist" title={playlist.name}>
    {#snippet meta()}
      {#if playlist.description}<div>{playlist.description}</div>{/if}
      <div><strong>{playlist.owner}</strong> · {count(list.total ?? playlist.trackCount, 'song')}{length ? ` · ${duration(length)}` : ''}</div>
    {/snippet}
    {#snippet actions()}
      <button class="play-fab big" aria-label="Play {playlist.name}" disabled={list.total === 0} onclick={() => playContext(id)}><Icon name="play" size={24} /></button>
      <button class="pill" disabled={!list.total} onclick={() => shuffleContext(id)}><Icon name="shuffle" />Shuffle</button>
      {#if !playlist.editable}
        <button class="pill" onclick={() => followPlaylist(playlist, !playlist.followed).then(header.retry)}>{playlist.followed ? 'In your library' : 'Add to library'}</button>
      {/if}
      <button class="icon" aria-label="Playlist options" title="Playlist options" onclick={(e) => openMenuAt(e.currentTarget, playlistMenu(playlist))}><Icon name="more" /></button>
    {/snippet}
    {#snippet aside()}
      {#if list.total}
        <label class="filter"><Icon name="search" size={14} /><input bind:value={filter} placeholder="Filter songs" aria-label="Filter songs" /></label>
      {/if}
    {/snippet}
  </Hero>

  {#if list.error}
    <Status error={list.error} retry={list.refresh} />
  {:else if list.total === null}
    <Skeleton />
  {:else if !list.total}
    <Status icon="list" title="This playlist is empty" body="Right-click any song and choose “Add to playlist”." />
  {:else if indices && !indices.length}
    <Status compact icon="search" title={loadedAll ? 'No matches' : 'Searching…'} body={loadedAll ? `Nothing matches “${filter}”.` : 'Loading the rest of the playlist.'} />
  {:else}
    <TrackList label={playlist.name} tracks={list.items} {indices} contextUri={id} {playlist} sortable {play} onrange={range} />
  {/if}
{/if}
