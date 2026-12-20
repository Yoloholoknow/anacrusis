<!-- Equal columns of cards. A shelf shows one full row and links to the rest. -->
<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';

  let {
    items, card, title = '', rows = 0, more, min = 156,
  }: { items: T[]; card: Snippet<[T, number]>; title?: string; rows?: number; more?: () => void; min?: number } = $props();

  let width = $state(800);
  // Wide windows get bigger covers, not just more of them.
  const columns = $derived(Math.max(2, Math.floor((width + 16) / ((width > 1100 ? min * 1.16 : min) + 16))));
  const shown = $derived(rows ? items.slice(0, columns * rows) : items);
</script>

<section>
  {#if title}
    <div class="heading">
      <h2>{title}</h2>
      {#if more && shown.length < items.length}<button class="text-button" onclick={more}>Show all</button>{/if}
    </div>
  {/if}
  <div class="grid" bind:clientWidth={width} style:grid-template-columns="repeat({columns}, minmax(0, 1fr))">
    {#each shown as item, i (i)}{@render card(item, i)}{/each}
  </div>
</section>

<style>
  .grid {
    display: grid;
    gap: var(--space-3);
  }
  .heading {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }
</style>
