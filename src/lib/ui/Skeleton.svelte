<!-- Placeholders in the shape of what is coming. -->
<script lang="ts">
  let { kind = 'rows', n = 8 }: { kind?: 'rows' | 'cards' | 'page'; n?: number } = $props();
</script>

<div data-testid="loading" aria-label="Loading">
  {#if kind === 'page'}
    <div class="hero"><i class="art"></i><span><i style:width="80px"></i><i class="big"></i><i style:width="200px"></i></span></div>
  {/if}
  {#if kind === 'cards'}
    <div class="cards">
      {#each { length: n }, i (i)}<div><i class="art"></i><i style:width="70%"></i><i style:width="45%"></i></div>{/each}
    </div>
  {:else}
    {#each { length: n }, i (i)}
      <div class="row"><i class="thumb"></i><i style:width="{30 + ((i * 13) % 30)}%"></i><i style:width="{12 + ((i * 7) % 14)}%"></i></div>
    {/each}
  {/if}
</div>

<style>
  i {
    display: block;
    height: 12px;
    border-radius: var(--radius-1);
    background: var(--surface-raised);
    animation: pulse 1.4s ease-in-out infinite;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    gap: var(--space-3);
  }
  .cards div {
    display: grid;
    gap: var(--space-2);
  }
  .art {
    height: auto;
    aspect-ratio: 1;
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 52px;
  }
  .thumb {
    width: 40px;
    height: 40px;
  }
  .hero {
    display: flex;
    align-items: flex-end;
    gap: var(--space-4);
    padding-bottom: var(--space-4);
  }
  .hero .art {
    width: 200px;
    height: 200px;
  }
  .hero span {
    display: grid;
    flex: 1;
    gap: var(--space-3);
  }
  .big {
    width: 60%;
    height: 40px;
  }
  @keyframes pulse {
    50% { opacity: 0.45; }
  }
</style>
