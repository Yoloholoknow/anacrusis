<!-- Back, forward and search, over the content. Empty space drags the window. -->
<script lang="ts">
  import { app, back, forward, navigate } from '../app.svelte';
  import Icon from '../ui/Icon.svelte';

  let { scrolled }: { scrolled: boolean } = $props();

  let input = $state<HTMLInputElement>();

  $effect(() => {
    // Consumed, so that a later remount (after lyrics) does not grab the keys.
    if (app.searchFocus && input) {
      app.searchFocus = 0;
      input.focus();
      input.select();
    }
  });

  function typed() {
    if (app.route.view !== 'search') navigate('search');
  }
  function keys(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    if (app.query) app.query = '';
    else input!.blur();
  }
</script>

<div class={['bar', { scrolled }]} data-tauri-drag-region>
  <button class="icon nav" aria-label="Back" title="Back (⌘[)" disabled={!app.past.length} onclick={back}><Icon name="back" /></button>
  <button class="icon nav" aria-label="Forward" title="Forward (⌘])" disabled={!app.future.length} onclick={forward}><Icon name="forward" /></button>
  <label class="search">
    <Icon name="search" size={16} />
    <input
      bind:this={input}
      bind:value={app.query}
      oninput={typed}
      onfocus={() => app.query && typed()}
      onkeydown={keys}
      placeholder="Search songs, albums, artists"
      aria-label="Search"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
    />
    {#if app.query}
      <button class="icon clear" aria-label="Clear search" onclick={() => { app.query = ''; input!.focus(); }}><Icon name="close" size={14} /></button>
    {:else}
      <kbd>⌘K</kbd>
    {/if}
  </label>
</div>

<style>
  .bar {
    position: absolute;
    inset: 0 0 auto 0;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--topbar-height);
    padding: 0 var(--gutter);
  }
  .bar.scrolled {
    background: var(--bg);
  }
  .nav {
    background: rgb(0 0 0 / 0.3);
  }
  .search {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 360px;
    max-width: 100%;
    height: 36px;
    margin-left: var(--space-2);
    padding: 0 var(--space-2) 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: 999px;
    background: rgb(0 0 0 / 0.3);
    color: var(--text-dim);
  }
  .search:focus-within {
    border-color: var(--accent);
    color: var(--text);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: none;
  }
  .clear {
    width: 24px;
    height: 24px;
  }
  kbd {
    padding: 0 var(--space-2);
    color: var(--text-faint);
    font: var(--text-s) var(--font);
  }
</style>
