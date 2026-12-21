<!-- The window: sidebar, content, now-playing panel and player bar. -->
<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { slide } from 'svelte/transition';
  import { app, loadPlaylists, start } from './lib/app.svelte';
  import type { ViewName } from './lib/backend/types';
  import LyricsView from './lib/lyrics/LyricsView.svelte';
  import { clearCache } from './lib/resource.svelte';
  import Banner from './lib/shell/Banner.svelte';
  import Gate from './lib/shell/Gate.svelte';
  import PlayerBar from './lib/shell/PlayerBar.svelte';
  import RightPanel from './lib/shell/RightPanel.svelte';
  import Sidebar from './lib/shell/Sidebar.svelte';
  import TopBar from './lib/shell/TopBar.svelte';
  import { openQueue, panel, showingQueue } from './lib/shell/panel.svelte';
  import { exitImmersive, screen, syncFullscreen } from './lib/shell/screen.svelte';
  import { shortcut, usedPointer } from './lib/shortcuts';
  import DialogBox from './lib/ui/DialogBox.svelte';
  import Menu from './lib/ui/Menu.svelte';
  import QuickJump from './lib/ui/QuickJump.svelte';
  import Toasts from './lib/ui/Toasts.svelte';
  import Album from './lib/views/Album.svelte';
  import Artist from './lib/views/Artist.svelte';
  import Devices from './lib/views/Devices.svelte';
  import Home from './lib/views/Home.svelte';
  import Liked from './lib/views/Liked.svelte';
  import Playlist from './lib/views/Playlist.svelte';
  import Search from './lib/views/Search.svelte';
  import Settings from './lib/views/Settings.svelte';

  const views = {
    home: Home, search: Search, liked: Liked, playlist: Playlist, album: Album,
    artist: Artist, devices: Devices, settings: Settings,
  } satisfies Record<Exclude<ViewName, 'lyrics' | 'queue'>, unknown>;

  onMount(() => {
    void start();
    void syncFullscreen();
  });

  const inLyrics = $derived(app.route.view === 'lyrics');
  const View = $derived(app.route.view === 'lyrics' || app.route.view === 'queue' ? null : views[app.route.view]);
  const signedIn = $derived(app.snapshot?.auth.state === 'signedIn');
  const immersive = $derived(signedIn && inLyrics && screen.immersive);
  const showPanel = $derived(panel.open && !immersive);
  const key = $derived(`${app.route.view} ${app.route.uri}`);
  let scroller = $state<HTMLElement>();
  const still = window.matchMedia('(prefers-reduced-motion: reduce)');
  // Full screen lyrics take the whole grid at once, so the panel just goes.
  const slideTime = () => (still.matches || screen.immersive ? 0 : 240);
  let scrolled = $state(false);

  // The queue is a side panel; a saved or linked "queue" view opens it over Home.
  $effect(() => {
    if (app.route.view !== 'queue') return;
    untrack(() => {
      app.route = { view: 'home', uri: null };
      openQueue();
    });
  });

  // Leaving the lyrics by any road leaves full screen with them.
  $effect(() => {
    if (!inLyrics || !signedIn) untrack(exitImmersive);
  });

  $effect(() => {
    void app.revisions.playlists;
    if (signedIn) untrack(() => void loadPlaylists());
    else clearCache();
  });

  // Back and forward return to the same place in the list.
  $effect(() => {
    void key;
    if (!scroller) return;
    const element = scroller;
    const top = untrack(() => app.route.scroll ?? 0);
    void tick().then(() => {
      element.scrollTop = top;
      scrolled = element.scrollTop > 8;
    });
  });
</script>

<svelte:window onkeydown={shortcut} onpointerdowncapture={usedPointer} onresize={syncFullscreen} />
<!-- The browser's own menu has nothing useful in it. -->
<svelte:document oncontextmenu={(e) => !(e.target as Element).closest?.('input, textarea') && e.preventDefault()} />

{#if !app.snapshot}
  <div class="drag" data-tauri-drag-region></div>
  <p class="boot" data-testid="boot">{app.error ? app.error.message : 'Starting…'}</p>
{:else if !signedIn}
  <div class="drag" data-tauri-drag-region></div>
  <Gate />
{:else}
  <div class={['shell', { immersive, queue: showingQueue() }]} data-testid="shell">
    {#if !immersive}<Sidebar />{/if}
    <main data-testid={inLyrics ? 'lyrics-main' : `view-${app.route.view}`}>
      {#if !immersive}<TopBar scrolled={!inLyrics && scrolled} />{/if}
      <Banner />
      {#if inLyrics}
        <div class={['lyrics', { below: !immersive }]}><LyricsView /></div>
      {:else if View}
        <div class={['scroll', { scrolled }]} data-scroller bind:this={scroller} onscroll={() => (scrolled = scroller!.scrollTop > 8)}>
          <div class="content">
            {#key key}
              <div class="page"><View /></div>
            {/key}
          </div>
        </div>
      {/if}
    </main>
    {#if showPanel}
      <div class="panel-slot" transition:slide={{ axis: 'x', duration: slideTime() }}><RightPanel /></div>
    {/if}
    {#if !immersive}<PlayerBar />{/if}
  </div>
{/if}
<Menu />
<QuickJump />
<DialogBox />
<Toasts />
{#if app.snapshot && app.error}
  <div class="error" role="alert" data-testid="action-error">
    <span>{app.error.message}</span>
    <button class="text-button" onclick={() => (app.error = null)}>Dismiss</button>
  </div>
{/if}

<style>
  .drag {
    position: fixed;
    inset: 0 0 auto 0;
    height: var(--titlebar-height);
    z-index: 1;
  }
  .boot {
    display: grid;
    place-items: center;
    height: 100%;
    margin: 0;
    color: var(--text-dim);
  }
  .error {
    position: fixed;
    right: var(--space-3);
    bottom: calc(var(--playerbar-height) + var(--space-3));
    z-index: 16;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    max-width: 440px;
    padding: var(--space-2) var(--space-3);
    background: #2a1a20;
    border: 1px solid rgb(255 138 138 / 0.4);
    border-radius: var(--radius-2);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
    animation: enter-rise var(--medium) var(--ease);
  }
  .shell {
    display: grid;
    grid-template: 'side main panel' minmax(0, 1fr) 'bar bar bar' var(--playerbar-height) / var(--sidebar-width) minmax(0, 1fr) auto;
    height: 100%;
  }
  .panel-slot {
    grid-area: panel;
    display: flex;
    justify-content: flex-start;
    width: var(--panel-width);
    min-height: 0;
    overflow: hidden;
  }
  /* The panel keeps its width while the slot opens and closes around it. */
  .panel-slot > :global(aside) {
    flex: none;
    width: var(--panel-width);
  }
  .page {
    animation: enter-rise var(--medium) var(--ease);
  }
  main {
    grid-area: main;
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: hidden auto;
    container-type: inline-size;
  }
  .content {
    padding: var(--topbar-height) var(--gutter) var(--space-5);
  }
  .lyrics {
    flex: 1;
    min-height: 0;
    animation: enter-fade 0.35s var(--ease);
  }
  .shell.immersive .lyrics {
    animation: settle 0.5s var(--ease);
  }
  .lyrics.below {
    padding-top: var(--topbar-height);
  }
  .shell.immersive {
    grid-template: 'main' minmax(0, 1fr) / minmax(0, 1fr);
  }
  @media (max-width: 1099px) {
    .shell:not(.immersive) {
      position: relative;
      grid-template: 'side main' minmax(0, 1fr) 'bar bar' var(--playerbar-height) / var(--sidebar-width) minmax(0, 1fr);
    }
    .shell > .panel-slot {
      display: none;
    }
    /* No room for a column: the queue slides over the page instead. */
    .shell.queue > .panel-slot {
      display: flex;
      position: absolute;
      top: 0;
      right: 0;
      bottom: var(--playerbar-height);
      width: var(--panel-width);
      z-index: 5;
      box-shadow: -16px 0 40px rgb(0 0 0 / 0.5);
    }
    .panel-slot :global(.now-tab) {
      display: none;
    }
  }
</style>
