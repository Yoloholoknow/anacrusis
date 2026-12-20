<!-- Cover art, with a drawn stand-in when there is none. -->
<script lang="ts">
  import Icon from './Icon.svelte';

  let { src, round = false, icon = 'disc' }: { src: string | null; round?: boolean; icon?: string } = $props();
  let broken = $state<string | null>(null);
</script>

<span class={['cover', { round }]}>
  {#if src && src !== broken}
    {#key src}
      <img {src} alt="" loading="lazy" decoding="async" draggable="false" onerror={() => (broken = src)} />
    {/key}
  {:else if icon === 'liked'}
    <span class="liked"><Icon name="heart-fill" size={24} /></span>
  {:else}
    <Icon name={icon} size={24} />
  {/if}
</span>

<style>
  .cover {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 100%;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: var(--radius-1);
    background: var(--surface-raised);
    color: var(--text-faint);
  }
  .round {
    border-radius: 50%;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    animation: enter-fade 0.35s var(--ease);
  }
  .liked {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    background: linear-gradient(140deg, #8b9cff, #4b3fa8);
    color: #fff;
  }
  .liked :global(svg) {
    width: 45%;
    height: 45%;
  }
</style>
