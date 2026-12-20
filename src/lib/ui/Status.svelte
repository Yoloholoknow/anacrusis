<!-- Empty and error states: what happened and what to do next. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { BackendError } from '../backend/types';
  import Icon from './Icon.svelte';

  let {
    icon = 'disc', title = '', body = '', error = null, retry, compact = false, children,
  }: {
    icon?: string; title?: string; body?: string; error?: BackendError | null;
    retry?: () => void; compact?: boolean; children?: Snippet;
  } = $props();

  const heading = $derived(title || (error?.code === 'offline' ? 'You are offline' : 'Something went wrong'));
</script>

<div class={['status', { compact }]} data-testid={error ? 'error' : 'empty'}>
  <span class="mark"><Icon name={error?.code === 'offline' ? 'offline' : icon} size={28} /></span>
  <h2>{heading}</h2>
  <p>{error?.message ?? body}</p>
  {#if retry}<button class="pill primary" onclick={retry}>Try again</button>{/if}
  {@render children?.()}
</div>

<style>
  .status {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    min-height: 320px;
    padding: var(--space-5);
    text-align: center;
  }
  .compact {
    min-height: 0;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent);
  }
  h2 {
    margin: var(--space-2) 0 0;
    font-size: var(--text-l);
  }
  p {
    max-width: 420px;
    margin: 0 0 var(--space-2);
    color: var(--text-dim);
  }
</style>
