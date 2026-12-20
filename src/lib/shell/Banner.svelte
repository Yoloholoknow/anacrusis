<!-- Connection trouble, said once, above the content. -->
<script lang="ts">
  import { app } from '../app.svelte';
  import Icon from '../ui/Icon.svelte';

  const connection = $derived(app.snapshot!.connection);
  const text = $derived(
    connection.state === 'offline' ? 'You are offline. Playback and your library will return when the connection does.'
    : connection.state === 'reconnecting' ? 'Reconnecting to Spotify…'
    : connection.state === 'connecting' ? 'Connecting to Spotify…'
    : '',
  );
</script>

{#if text}
  <div class={['banner', connection.state]} role="status" data-testid="banner">
    <Icon name="offline" size={16} />
    <span title={connection.message ?? ''}>{text}</span>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-2);
    margin: var(--topbar-height) var(--gutter) 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-2);
    background: var(--accent-soft);
    z-index: 3;
  }
  .offline {
    background: rgb(255 138 138 / 0.14);
  }
  /* The banner already cleared the top bar. */
  .banner + :global(.scroll > .content) {
    padding-top: var(--space-3);
  }
  /* The header wash would start with a hard edge under the banner. */
  .banner + :global(.scroll .hero .wash) {
    display: none;
  }
</style>
