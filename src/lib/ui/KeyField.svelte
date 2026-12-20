<!-- One value kept in config.toml: a client ID, or a secret key that is never
     shown again once saved. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { BackendError } from '../backend/types';

  let {
    label, hint, value = '', secret = false, saved = false, save, remove,
  }: {
    label: string;
    hint: string | Snippet;
    /** The current value, for one that is not secret. */
    value?: string;
    secret?: boolean;
    /** A secret is stored already. */
    saved?: boolean;
    save: (entered: string) => Promise<unknown>;
    remove?: () => Promise<unknown>;
  } = $props();

  const id = $props.id();
  // Follows `value` until typed over.
  let entered = $derived(value);
  let busy = $state(false);
  let done = $state(false);
  // Shown by the field: a toast would cover what has to be fixed.
  let problem = $state('');
  const changed = $derived(entered.trim() !== '' && entered.trim() !== value);

  async function run(action: () => Promise<unknown>) {
    busy = true;
    done = false;
    problem = '';
    try {
      await action();
      if (secret) entered = '';
      done = true;
    } catch (error) {
      problem = (error as BackendError).message;
    } finally {
      busy = false;
    }
  }
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    void run(() => save(entered.trim()));
  };
</script>

<form class="field" onsubmit={submit}>
  <div class="column">
    <label for={id}><strong>{label}</strong></label>
    <small>{#if typeof hint === 'string'}{hint}{:else}{@render hint()}{/if}</small>
    <input {id} type={secret ? 'password' : 'text'} placeholder={secret && saved ? 'Saved. Paste to replace' : 'Paste here'}
      autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={entered} oninput={() => ((done = false), (problem = ''))} />
  </div>
  <button class="pill" disabled={busy || !changed}>{done && !changed ? 'Saved' : 'Save'}</button>
  {#if remove && saved}
    <button type="button" class="text-button" disabled={busy} onclick={() => run(remove)}>Remove</button>
  {/if}
  {#if problem}<p role="alert">{problem}</p>{/if}
</form>

<style>
  .field {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-2);
    text-align: left;
  }
  .column {
    display: flex;
    flex: 1 1 220px;
    flex-direction: column;
    min-width: 0;
  }
  small {
    color: var(--text-dim);
  }
  input {
    width: 100%;
    height: 32px;
    margin-top: var(--space-2);
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }
  p {
    flex-basis: 100%;
    margin: 0;
    color: var(--danger);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
