<!-- Results for the top bar's query, debounced; only the newest answer counts. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { app, backend, navigate } from '../app.svelte';
  import { albumMenu, artistMenu, openMenu, playContext, playlistMenu, playUris, trackMenu } from '../actions';
  import type { Album, Artist, BackendError, Playlist, SearchResults } from '../backend/types';
  import { count, names } from '../format';
  import { keep, kept, resource } from '../resource.svelte';
  import Cover from '../ui/Cover.svelte';
  import Grid from '../ui/Grid.svelte';
  import Icon from '../ui/Icon.svelte';
  import MediaCard from '../ui/MediaCard.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';
  import TrackList from '../ui/TrackList.svelte';

  const DEBOUNCE_MS = 250;
  const TABS = ['All', 'Songs', 'Albums', 'Artists', 'Playlists'] as const;
  // Back returns to the same results and tab while the new answer is fetched.
  interface Last { tab: (typeof TABS)[number]; results: SearchResults | null; answered: string }
  const saved = kept<Last>('search');
  const last = saved?.answered === app.query.trim() ? saved : null;
  let tab = $state<(typeof TABS)[number]>(last?.tab ?? 'All');
  let results = $state.raw<SearchResults | null>(last?.results ?? null);
  let answered = $state(last?.answered ?? '');
  $effect(() => keep('search', { tab, results, answered }));
  let error = $state.raw<BackendError | null>(null);
  let attempt = $state(0);
  let request = 0;

  const query = $derived(app.query.trim());

  $effect(() => {
    const q = query;
    void attempt;
    // Menus on the results offer Save or Follow, so they must not go stale.
    void `${app.revisions.albums} ${app.revisions.artists} ${app.revisions.playlists}`;
    const id = ++request;
    untrack(() => (error = null));
    if (!q) {
      untrack(() => (results = null, (answered = '')));
      return;
    }
    const timer = setTimeout(() => {
      backend.search(q).then(
        (value) => id === request && ((results = value), (answered = q)),
        (e: BackendError) => id === request && (error = e),
      );
    }, DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  // With nothing typed, offer the artists and albums you already play.
  const home = resource(() => 'home', () => backend.getHome());

  const total = $derived(results ? results.tracks.length + results.albums.length + results.artists.length + results.playlists.length : 0);
  const top = $derived.by(() => {
    if (!results) return null;
    const q = answered.toLocaleLowerCase();
    const named = (name: string) => name.toLocaleLowerCase().startsWith(q);
    const artist = results.artists.find((a) => named(a.name));
    if (artist) return { title: artist.name, kind: 'Artist', cover: artist.coverUrl, round: true, uri: artist.uri, open: () => navigate('artist', artist.uri), play: () => playContext(artist.uri), menu: () => artistMenu(artist) };
    const album = results.albums.find((a) => named(a.name));
    if (album) return { title: album.name, kind: `Album · ${names(album.artists)}`, cover: album.coverUrl, round: false, uri: album.uri, open: () => navigate('album', album.uri), play: () => playContext(album.uri), menu: () => albumMenu(album) };
    const track = results.tracks[0];
    if (track) return { title: track.title, kind: `Song · ${names(track.artists)}`, cover: track.coverUrl, round: false, uri: track.uri, open: () => navigate('album', track.album.uri), play: () => playUris([track.uri]), menu: () => trackMenu(track, () => void playUris([track.uri])) };
    return null;
  });
  const play = (i: number) => playUris(results!.tracks.map((t) => t.uri), i);
</script>

{#snippet album(a: Album)}
  <MediaCard title={a.name} sub={names(a.artists)} cover={a.coverUrl} open={() => navigate('album', a.uri)} play={() => playContext(a.uri)} menu={() => albumMenu(a)} />
{/snippet}
{#snippet artist(a: Artist)}
  <MediaCard round title={a.name} sub="Artist" cover={a.coverUrl} icon="person" open={() => navigate('artist', a.uri)} play={() => playContext(a.uri)} menu={() => artistMenu(a)} />
{/snippet}
{#snippet playlist(p: Playlist)}
  <MediaCard title={p.name} sub="{count(p.trackCount, 'song')} · {p.owner}" cover={p.coverUrl} icon="list" open={() => navigate('playlist', p.uri)} play={() => playContext(p.uri)} menu={() => playlistMenu(p)} />
{/snippet}

{#if !query}
  <h1>Search</h1>
  {#if home.data}
    {#if home.data.topArtists.length}<Grid title="Your top artists" min={120} rows={1} items={home.data.topArtists} card={artist} />{/if}
    {#if home.data.albums.length}<Grid title="Your albums" rows={2} items={home.data.albums} card={album} />{/if}
  {:else if home.error}
    <Status error={home.error} retry={home.retry} />
  {/if}
{:else}
  <div class="tabs" role="tablist" aria-label="Result type">
    {#each TABS as name (name)}
      <button class="pill" role="tab" aria-selected={tab === name} onclick={() => (tab = name)}>{name}</button>
    {/each}
    {#if answered !== query && !error}<span class="busy" role="status">Searching…</span>{/if}
  </div>
  {#if error}
    <Status {error} retry={() => attempt++} />
  {:else if !results}
    <Skeleton />
  {:else if !total}
    <Status icon="search" title="No results" body={`Nothing matches “${answered}”. Check the spelling or try fewer words.`} />
  {:else}
    <div data-testid="results" data-query={answered}>
      {#if tab === 'All'}
        <div class={['lead', { alone: !results.tracks.length }]}>
          {#if top}
            <section>
              <h2>Top result</h2>
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="best" data-testid="top-result" oncontextmenu={(e) => openMenu(e, top.menu())}>
                <button class="open" onclick={top.open}>
                  <span class="art"><Cover src={top.cover} round={top.round} /></span>
                  <strong>{top.title}</strong>
                  <span>{top.kind}</span>
                </button>
                <button class="play-fab big" aria-label="Play top result" onclick={top.play}><Icon name="play" size={24} /></button>
              </div>
            </section>
          {/if}
          {#if results.tracks.length}
            <section>
              <h2>Songs</h2>
              <TrackList label="Song results" tracks={results.tracks.slice(0, 5)} header={false} showAlbum={false} {play} />
            </section>
          {/if}
        </div>
        {#if results.artists.length}<Grid title="Artists" rows={1} items={results.artists} card={artist} />{/if}
        {#if results.albums.length}<Grid title="Albums" rows={1} items={results.albums} card={album} />{/if}
        {#if results.playlists.length}<Grid title="Playlists" rows={1} items={results.playlists} card={playlist} />{/if}
      {:else if tab === 'Songs' && results.tracks.length}
        <TrackList label="Song results" tracks={results.tracks} {play} />
      {:else if tab === 'Albums' && results.albums.length}
        <Grid items={results.albums} card={album} />
      {:else if tab === 'Artists' && results.artists.length}
        <Grid items={results.artists} card={artist} />
      {:else if tab === 'Playlists' && results.playlists.length}
        <Grid items={results.playlists} card={playlist} />
      {:else}
        <Status compact icon="search" title="No {tab.toLowerCase()}" body={`No ${tab.toLowerCase()} match “${answered}”.`} />
      {/if}
    </div>
  {/if}
{/if}

<style>
  h1 {
    margin: var(--space-2) 0 var(--space-2);
    font-size: var(--text-xl);
  }
  .tabs {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) 0 var(--space-3);
  }
  .tabs .pill {
    height: 32px;
  }
  .tabs [aria-selected='true'] {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .busy {
    color: var(--text-faint);
    font-size: var(--text-s);
  }
  .lead {
    display: grid;
    grid-template-columns: minmax(272px, 1fr) minmax(0, 1.5fr);
    gap: var(--space-4);
  }
  .lead h2 {
    margin-top: 0;
  }
  .lead.alone {
    grid-template-columns: minmax(0, 420px);
  }
  .best {
    position: relative;
    height: 260px;
    border-radius: var(--radius-3);
    background: var(--hover);
  }
  .best:hover {
    background: var(--selected);
  }
  .open {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: flex-start;
    gap: var(--space-1);
    width: 100%;
    height: 100%;
    padding: var(--space-4);
    border: 0;
    border-radius: inherit;
    background: none;
    text-align: left;
    color: var(--text-dim);
  }
  .art {
    width: 128px;
    margin-bottom: auto;
  }
  strong {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    max-width: 100%;
    overflow: hidden;
    overflow-wrap: anywhere;
    color: var(--text);
    font-size: 24px;
    line-height: 1.2;
  }
  .open > span:last-child {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  /* Top right, so it never competes with a long name. */
  .best .play-fab {
    position: absolute;
    top: var(--space-4);
    right: var(--space-4);
  }
  @container (max-width: 640px) {
    .lead {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
