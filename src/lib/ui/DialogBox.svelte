<!-- Confirm and name prompts, on the native <dialog> for focus trapping. -->
<script lang="ts">
  import { tick } from 'svelte';
  import { app } from '../app.svelte';

  let element = $state<HTMLDialogElement>();
  let value = $state('');
  const dialog = $derived(app.dialog);

  $effect(() => {
    if (!dialog || !element) return;
    value = dialog.value ?? '';
    element.showModal();
    // Selected only once the input shows the old name, or typing would append.
    if (dialog.value !== undefined) void tick().then(() => element?.querySelector('input')?.select());
    else element.querySelector<HTMLElement>(dialog.danger ? '.cancel' : '.confirm')?.focus();
  });

  function close(result: string | null) {
    const done = app.dialog?.done;
    element?.close();
    app.dialog = null;
    done?.(result);
  }
</script>

{#if dialog}
  <dialog bind:this={element} data-testid="dialog" oncancel={(e) => (e.preventDefault(), close(null))} onkeydown={(e) => e.stopPropagation()}>
    <form onsubmit={(e) => (e.preventDefault(), close(value))}>
      <h2>{dialog.title}</h2>
      {#if dialog.body}<p>{dialog.body}</p>{/if}
      {#if dialog.value !== undefined}
        <input bind:value aria-label="Name" placeholder="Playlist name" maxlength="100" autocomplete="off" />
      {/if}
      <div class="row">
        <button type="button" class="pill cancel" onclick={() => close(null)}>Cancel</button>
        <button type="submit" class={['pill', 'confirm', dialog.danger ? 'destructive' : 'primary']} disabled={dialog.value !== undefined && !value.trim()}>
          {dialog.confirmLabel}
        </button>
      </div>
    </form>
  </dialog>
{/if}

<style>
  dialog {
    width: 400px;
    max-width: calc(100vw - 48px);
    padding: var(--space-4);
    background: var(--surface-raised);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: var(--radius-3);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.6);
    animation: enter-pop 200ms var(--ease);
  }
  dialog::backdrop {
    background: rgb(5 6 9 / 0.65);
    animation: enter-fade 200ms var(--ease);
  }
  h2 {
    margin: 0 0 var(--space-2);
    font-size: var(--text-l);
    overflow-wrap: anywhere;
  }
  p {
    margin: 0 0 var(--space-3);
    color: var(--text-dim);
    overflow-wrap: anywhere;
  }
  input {
    width: 100%;
    height: 40px;
    margin: var(--space-2) 0;
    padding: 0 var(--space-3);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-2);
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
</style>
