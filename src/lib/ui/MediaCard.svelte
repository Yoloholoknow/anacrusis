<!-- A cover in a grid: click opens, the round button plays, right-click for more. -->
<script lang="ts">
  import { openMenu } from '../actions';
  import type { MenuItem } from '../app.svelte';
  import Cover from './Cover.svelte';
  import Icon from './Icon.svelte';

  let {
    title, sub, cover, open, play, menu, round = false, icon = 'disc', current = false,
  }: {
    title: string; sub: string; cover: string | null; open: () => void; play?: () => void;
    menu?: () => MenuItem[]; round?: boolean; icon?: string; current?: boolean;
  } = $props();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class={['card', { current }]} data-testid="card" oncontextmenu={(e) => menu && openMenu(e, menu())}>
  <button class="open" onclick={open} title="{title} — {sub}">
    <span class="art"><Cover src={cover} {round} {icon} /></span>
    <span class="name">{title}</span>
    <span class="sub">{sub}</span>
  </button>
  {#if play}
    <span class="float">
      <button class="play-fab" aria-label="Play {title}" onclick={play}><Icon name="play" size={18} /></button>
    </span>
  {/if}
</div>

<style>
  .card {
    position: relative;
    min-width: 0;
    border-radius: var(--radius-2);
    background: var(--hover-soft);
    transition: background var(--fast);
  }
  .card:hover {
    background: var(--hover);
  }
  .open {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: var(--space-2);
    border: 0;
    border-radius: inherit;
    background: none;
    text-align: left;
  }
  .art {
    width: 100%;
    margin-bottom: var(--space-2);
  }
  .art :global(.cover:not(.round)) {
    border-radius: var(--radius-2);
  }
  .name,
  .sub {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name {
    font-weight: 600;
  }
  .current .name {
    color: var(--accent);
  }
  .sub {
    color: var(--text-dim);
    font-size: var(--text-s);
  }
  /* A square over the art, so the button sits in its corner. */
  .float {
    position: absolute;
    top: var(--space-2);
    left: var(--space-2);
    right: var(--space-2);
    display: flex;
    align-items: flex-end;
    justify-content: flex-end;
    aspect-ratio: 1;
    padding: var(--space-2);
    pointer-events: none;
  }
  .float button {
    pointer-events: auto;
    opacity: 0;
    transform: translateY(8px);
    transition: opacity var(--fast), transform var(--fast) var(--ease);
  }
  .card:hover .float button,
  .float button:focus-visible {
    opacity: 1;
    transform: none;
  }
</style>
