<!-- Navigation and the user's playlists, pinned ones first. -->
<script lang="ts">
  import { app, loadPlaylists, navigate } from '../app.svelte';
  import { createPlaylist, openMenu, playlistMenu } from '../actions';
  import type { Playlist, ViewName } from '../backend/types';
  import { toggleSearch } from '../shortcuts';
  import Cover from '../ui/Cover.svelte';
  import Icon from '../ui/Icon.svelte';

  const links: [ViewName, string, string][] = [
    ['home', 'Home', 'home'], ['search', 'Search', 'search'], ['liked', 'Liked Songs', 'heart'],
    ['album', 'Albums', 'disc'], ['artist', 'Artists', 'person'], ['playlist', 'All playlists', 'list'],
  ];
  let filter = $state('');

  const playlists = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    const all = (app.playlists ?? []).filter((p) => p.name.toLowerCase().includes(q));
    return [...all.filter((p) => p.pinned), ...all.filter((p) => !p.pinned)];
  });
  const playing = $derived(app.snapshot!.playback.position.playing ? app.snapshot!.playback.contextUri : null);
</script>

{#snippet row(playlist: Playlist)}
  <button
    class={['playlist', { active: app.route.uri === playlist.uri }]}
    title={playlist.name}
    aria-current={app.route.uri === playlist.uri ? 'page' : undefined}
    onclick={() => navigate('playlist', playlist.uri)}
    oncontextmenu={(e) => openMenu(e, playlistMenu(playlist))}
  >
    <span class="thumb"><Cover src={playlist.coverUrl} icon="list" /></span>
    <span class="text">
      <span class={['name', { playing: playing === playlist.uri }]}>{playlist.name}</span>
      <small>{playlist.pinned ? 'Pinned · ' : ''}{playlist.owner}</small>
    </span>
    {#if playing === playlist.uri}<span class="eq"><i></i><i></i><i></i></span>{/if}
  </button>
{/snippet}

<nav aria-label="Library" data-testid="sidebar">
  <div class="traffic" data-tauri-drag-region></div>
  <div class="links">
    {#each links as [view, label, icon] (view)}
      {const active = $derived(app.route.view === view && !app.route.uri)}
      <button class={['link', { active }]} aria-current={active ? 'page' : undefined} onclick={() => (view === 'search' ? toggleSearch() : navigate(view))}>
        <Icon name={icon} />
        {label}
      </button>
    {/each}
  </div>

  <div class="heading">
    <h2>Playlists</h2>
    <button class="icon" aria-label="New playlist" title="New playlist" onclick={() => createPlaylist()}><Icon name="plus" size={16} /></button>
  </div>
  {#if (app.playlists?.length ?? 0) > 8}
    <label class="filter"><Icon name="search" size={14} /><input bind:value={filter} placeholder="Find a playlist" aria-label="Find a playlist" /></label>
  {/if}
  <div class="list" data-testid="sidebar-playlists">
    {#each playlists as playlist (playlist.uri)}
      {@render row(playlist)}
    {:else}
      <p>
        {#if app.playlists === null}Loading…
        {:else if app.playlistsError}{app.playlistsError.message}
          <button class="text-button" onclick={loadPlaylists}>Try again</button>
        {:else if filter}No playlist matches.
        {:else}No playlists yet. Use + to make one.{/if}
      </p>
    {/each}
  </div>

  <div class="foot">
    <button class={['link', { active: app.route.view === 'settings' }]} onclick={() => navigate('settings')}>
      <Icon name="settings" />Settings
    </button>
  </div>
</nav>

<style>
  nav {
    grid-area: side;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
    border-right: 1px solid var(--border);
  }
  .traffic {
    flex: none;
    height: var(--titlebar-height);
  }
  .links,
  .foot {
    flex: none;
    padding: 0 var(--space-2);
  }
  .foot {
    padding-block: var(--space-2);
    border-top: 1px solid var(--border);
  }
  .link,
  .playlist {
    position: relative;
    display: flex;
    align-items: center;
    width: 100%;
    border: 0;
    border-radius: var(--radius-2);
    background: none;
    color: var(--text-dim);
    text-align: left;
  }
  .link {
    gap: var(--space-3);
    height: 34px;
    padding: 0 var(--space-2);
    font-weight: 600;
  }
  .link:hover,
  .playlist:hover {
    background: var(--hover);
    color: var(--text);
  }
  .active {
    background: var(--hover);
    color: var(--text);
  }
  .active::before {
    content: '';
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
  }
  .heading {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-2) 0 var(--space-3);
    border-top: 1px solid var(--border);
  }
  h2 {
    margin: 0;
    color: var(--text-faint);
    font-size: var(--text-s);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .filter {
    flex: none;
    width: auto;
    max-width: none;
    margin: var(--space-1) var(--space-2);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--space-1) var(--space-2) var(--space-2);
  }
  .playlist {
    gap: var(--space-2);
    height: 48px;
    padding: 0 var(--space-2);
    content-visibility: auto;
    contain-intrinsic-height: 48px;
  }
  .thumb {
    width: 36px;
    flex: none;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name,
  small {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name {
    color: var(--text);
  }
  .name.playing {
    color: var(--accent);
  }
  small {
    color: var(--text-faint);
    font-size: var(--text-s);
  }
  p {
    padding: 0 var(--space-2);
    color: var(--text-faint);
    font-size: var(--text-s);
  }
  /* On short windows the lower links give the playlists room. */
  @media (max-height: 680px) {
    .link {
      height: 28px;
    }
    .playlist {
      height: 40px;
    }
    .thumb {
      width: 28px;
    }
    small {
      display: none;
    }
  }
</style>
