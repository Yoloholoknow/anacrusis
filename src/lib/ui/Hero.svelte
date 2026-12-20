<!-- Page header: the cover, washed out behind itself, is the screen's one bold moment. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import Cover from './Cover.svelte';

  let {
    cover, kind, title, round = false, icon = 'disc', meta, actions, aside,
  }: {
    cover: string | null; kind: string; title: string; round?: boolean; icon?: string;
    meta?: Snippet; actions?: Snippet; aside?: Snippet;
  } = $props();
</script>

<header class="hero">
  <div class="wash" aria-hidden="true">
    {#if cover}<img src={cover} alt="" />{:else}<span></span>{/if}
  </div>
  <div class="top">
    <div class="art"><Cover src={cover} {round} {icon} /></div>
    <div class="text">
      <span class="kind">{kind}</span>
      <h1 class={{ long: title.length > 28, huge: title.length > 60 }} {title}>{title}</h1>
      <div class="meta">{@render meta?.()}</div>
    </div>
  </div>
  <div class="actions">
    {@render actions?.()}
    <span class="spacer"></span>
    {@render aside?.()}
  </div>
</header>

<style>
  .hero {
    position: relative;
    isolation: isolate;
    margin: calc(-1 * var(--topbar-height)) calc(-1 * var(--gutter)) 0;
    padding: calc(var(--topbar-height) + var(--space-2)) var(--gutter) var(--space-3);
  }
  .wash {
    position: absolute;
    inset: 0 0 -96px;
    z-index: -1;
    overflow: hidden;
    pointer-events: none;
    -webkit-mask-image: linear-gradient(#000 35%, transparent);
    mask-image: linear-gradient(#000 35%, transparent);
  }
  .wash img,
  .wash span {
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: blur(64px) saturate(1.5);
    transform: scale(1.4);
    opacity: 0.5;
  }
  .wash span {
    display: block;
    background: var(--accent);
    opacity: 0.25;
  }
  .top {
    display: flex;
    align-items: flex-end;
    gap: var(--space-4);
  }
  .art {
    flex: none;
    width: clamp(128px, 20cqw, 224px);
    border-radius: var(--radius-1);
    filter: drop-shadow(0 16px 32px rgb(0 0 0 / 0.45));
  }
  .art :global(.cover) {
    border-radius: var(--radius-2);
  }
  .art :global(.round) {
    border-radius: 50%;
  }
  .text {
    min-width: 0;
  }
  .kind {
    color: var(--text-dim);
    font-size: var(--text-s);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  h1 {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    margin: var(--space-1) 0 var(--space-2);
    padding-bottom: 2px;
    font-size: clamp(32px, 6cqw, 64px);
    line-height: 1.08;
    letter-spacing: -0.025em;
    overflow-wrap: anywhere;
  }
  h1.long {
    font-size: clamp(28px, 4cqw, 44px);
  }
  h1.huge {
    font-size: clamp(20px, 3cqw, 32px);
  }
  .meta {
    color: var(--text-dim);
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-height: 56px;
    margin-top: var(--space-4);
  }
  .spacer {
    flex: 1;
  }
  /* Short windows: the songs matter more than the header. */
  @media (max-height: 680px) {
    .hero {
      padding-bottom: var(--space-2);
    }
    .art {
      width: 88px;
    }
    .kind {
      display: none;
    }
    .actions :global(.play-fab.big) {
      width: 44px;
      height: 44px;
    }
    h1,
    h1.long {
      font-size: 28px;
    }
    h1.huge {
      font-size: 20px;
    }
    .actions {
      min-height: 44px;
      margin-top: 12px;
    }
  }
</style>
