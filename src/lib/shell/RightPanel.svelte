<!-- The side panel: what is playing, large, or the whole queue as a list. -->
<script lang="ts">
  import { app, backend, navigate, report } from '../app.svelte';
  import type { Track } from '../backend/types';
  import { openMenu, playUris, trackMenu } from '../actions';
  import { count, duration, names } from '../format';
  import Cover from '../ui/Cover.svelte';
  import Icon from '../ui/Icon.svelte';
  import { closeQueue, openQueue, panel, showingQueue, togglePanel } from './panel.svelte';

  const track = $derived(app.snapshot!.playback.track);
  const queue = $derived(app.snapshot!.queue);
  const skip = (index: number) => backend.skipToQueueIndex(index).catch(report);
  const restart = () => backend.seek(0).then(() => backend.resume()).catch(report);
  // Spotify lists only the next 20, so a full list may go on: don't total it.
  const summary = $derived(
    queue.items.length >= 20
      ? `Next ${queue.items.length} songs`
      : `${count(queue.items.length, 'song')} · ${duration(queue.items.reduce((n, t) => n + t.durationMs, 0))}`,
  );
</script>

{#snippet row(item: Track, play: () => void, hint: string, current = false)}
  <li>
    <button class={{ current }} onclick={play} oncontextmenu={(e) => openMenu(e, trackMenu(item, () => void playUris([item.uri])))} title="{hint} {item.title}">
      <span class="thumb"><Cover src={item.coverUrl} /></span>
      <span class="text"><span class="name">{item.title}</span><small>{names(item.artists)}</small></span>
    </button>
  </li>
{/snippet}

<aside class={{ queue: panel.tab === 'queue' }} data-testid="right-panel">
  <header data-tauri-drag-region>
    <div class="tabs" role="group" aria-label="Panel">
      <button class={['tab', 'now-tab', { on: panel.tab === 'now' }]} aria-pressed={panel.tab === 'now'} onclick={() => (panel.tab = 'now')}>Now playing</button>
      <button class={['tab', { on: panel.tab === 'queue' }]} aria-pressed={panel.tab === 'queue'} onclick={openQueue}>Queue</button>
    </div>
    <button class="icon" aria-label="Close panel" title="Close panel" onclick={() => (showingQueue() ? closeQueue() : togglePanel())}><Icon name="close" size={16} /></button>
  </header>
  <div class="scroll">
    {#key panel.tab}
    <div class="tab-page">
    {#if panel.tab === 'queue'}
      {#if !queue.current && !queue.items.length}
        <p class="none">Nothing queued. Play a song, or right-click one and choose “Add to queue”.</p>
      {:else}
        {#if queue.current}
          <h4>Now playing</h4>
          <ul aria-label="Now playing">{@render row(queue.current, restart, 'Restart', true)}</ul>
        {/if}
        <div class="heading">
          <h4>Next up</h4>
          {#if queue.items.length}<span data-testid="queue-summary">{summary}</span>{/if}
        </div>
        {#if queue.items.length}
          <ul aria-label="Next up">
            {#each queue.items as item, i (i)}{@render row(item, () => skip(i), 'Skip to')}{/each}
          </ul>
        {:else}
          <p class="none">That’s the last song. Add more from any song’s menu.</p>
        {/if}
      {/if}
    {:else}
      {#if track}
        <button class="art" aria-label="Show lyrics" title="Show lyrics" onclick={() => navigate('lyrics')}>
          <Cover src={track.coverUrl} />
          <span><Icon name="lyrics" size={16} />Lyrics</span>
        </button>
        {#key track.uri}
          <div class="song">
            <h3 title={track.title}>{track.title}</h3>
            <p class="artists">{names(track.artists)}</p>
          </div>
        {/key}
      {:else}
        <p class="none">Nothing is playing. Pick a song and it shows up here.</p>
      {/if}

      {#if queue.items.length}
        <div class="heading">
          <h4>Up next</h4>
          <button class="text-button" onclick={openQueue}>Open queue</button>
        </div>
        <ul aria-label="Up next">
          {#each queue.items.slice(0, 5) as item, i (i)}{@render row(item, () => skip(i), 'Skip to')}{/each}
        </ul>
      {/if}
    {/if}
    </div>
    {/key}
  </div>
</aside>

<style>
  .tab-page {
    animation: enter-fade var(--medium) var(--ease);
  }
  .song {
    animation: enter-rise var(--medium) var(--ease);
  }
  aside {
    grid-area: panel;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
    border-left: 1px solid var(--border);
  }
  header {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    height: var(--topbar-height);
    padding: 0 var(--space-2) 0 var(--space-3);
  }
  .tabs {
    display: flex;
    gap: var(--space-1);
  }
  .tab {
    height: 28px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--text-dim);
    font-size: var(--text-s);
    font-weight: 600;
  }
  .tab:hover {
    color: var(--text);
  }
  .tab.on {
    background: var(--selected);
    color: var(--text);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 var(--space-3) var(--space-3);
  }
  .art {
    position: relative;
    display: block;
    width: 100%;
    max-width: min(100%, 38vh);
    margin: 0 auto;
    padding: 0;
    border: 0;
    border-radius: var(--radius-2);
    background: none;
    filter: drop-shadow(0 16px 24px rgb(0 0 0 / 0.4));
  }
  .art :global(.cover) {
    border-radius: var(--radius-2);
  }
  .art span {
    position: absolute;
    right: var(--space-2);
    bottom: var(--space-2);
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border-radius: 999px;
    background: rgb(0 0 0 / 0.65);
    font-size: var(--text-s);
    opacity: 0;
    transition: opacity var(--fast);
  }
  .art:hover span,
  .art:focus-visible span {
    opacity: 1;
  }
  h3 {
    margin: var(--space-3) 0 0;
    font-size: var(--text-l);
    line-height: 1.25;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .artists {
    margin: var(--space-1) 0 0;
    color: var(--text-dim);
  }
  .none {
    color: var(--text-faint);
  }
  .heading {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-top: var(--space-4);
  }
  h4 {
    margin: 0 0 var(--space-2);
    font-size: var(--text-m);
  }
  ul {
    margin: 0 calc(-1 * var(--space-2));
    padding: 0;
    list-style: none;
  }
  li button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-2);
    background: none;
    text-align: left;
  }
  li button:hover {
    background: var(--hover);
  }
  .thumb {
    width: 40px;
    flex: none;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .current .name {
    color: var(--accent);
  }
  .name,
  small {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .heading span {
    color: var(--text-faint);
    font-size: var(--text-s);
  }
  small {
    color: var(--text-dim);
    font-size: var(--text-s);
  }
</style>
