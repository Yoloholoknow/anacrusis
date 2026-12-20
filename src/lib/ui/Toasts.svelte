<script lang="ts">
  import { app } from '../app.svelte';
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
</script>

<div class="toasts" aria-live="polite">
  {#each app.toasts as toast (toast.id)}
    <p data-testid="toast" out:fade={{ duration: 200 }}><Icon name="check" size={16} /><span>{toast.message}</span></p>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    left: 50%;
    bottom: calc(var(--playerbar-height) + var(--space-3));
    z-index: 15;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    transform: translateX(-50%);
    pointer-events: none;
  }
  p {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 420px;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    background: #e9ebf5;
    color: #14161d;
    border-radius: 999px;
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
    animation: enter-rise 200ms var(--ease);
  }
  span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
