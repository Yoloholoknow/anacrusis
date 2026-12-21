<!-- ⌘P: type a few letters, jump to a screen or playlist, or run a library action. -->
<script lang="ts">
  import { tick } from 'svelte';
  import { app, backend, navigate, report, type MenuItem } from '../app.svelte';
  import { createPlaylist } from '../actions';
  import Icon from './Icon.svelte';

  let query = $state('');
  let at = $state(0);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLElement>();
  let opener: Element | null = null;

  const SCREENS: [string, string, () => void][] = [
    ['Home', 'home', () => navigate('home')],
    ['Search', 'search', () => navigate('search')],
    ['Liked Songs', 'heart', () => navigate('liked')],
    ['Lyrics', 'lyrics', () => navigate('lyrics')],
    ['Queue', 'queue', () => navigate('queue')],
    ['Devices', 'devices', () => navigate('devices')],
    ['Settings', 'settings', () => navigate('settings')],
  ];

  const all = $derived<MenuItem[]>([
    ...SCREENS.map(([label, icon, run]) => ({ label, icon, run })),
    ...(app.playlists ?? []).map((p) => ({ label: p.name, icon: 'list', run: () => navigate('playlist', p.uri) })),
    { label: 'New playlist…', icon: 'plus', run: () => void createPlaylist() },
    { label: 'Sign out', icon: 'person', run: () => backend.signOut().catch(report) },
  ]);

  // Every typed word must appear, in any order, ignoring case.
  const shown = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return all.filter((item) => words.every((w) => item.label.toLowerCase().includes(w)));
  });

  $effect(() => {
    if (app.quickJump) {
      query = '';
      at = 0;
      opener = document.activeElement;
      void tick().then(() => input?.focus());
    } else if (opener) {
      if (document.activeElement === document.body && opener instanceof HTMLElement) opener.focus({ preventScroll: true });
      opener = null;
    }
  });
  $effect(() => {
    void query;
    at = 0;
  });
  $effect(() => {
    void at;
    list?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
  });

  const close = () => (app.quickJump = false);
  function choose(item: MenuItem | undefined) {
    if (!item) return;
    close();
    item.run?.();
  }
  function keys(event: KeyboardEvent) {
    if (event.key === 'Escape' || ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'p')) close();
    else if (event.key === 'ArrowDown') at = shown.length ? (at + 1) % shown.length : 0;
    else if (event.key === 'ArrowUp') at = shown.length ? (at - 1 + shown.length) % shown.length : 0;
    else if (event.key === 'Enter') choose(shown[at]);
    else if (event.key === 'Tab') close();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

{#if app.quickJump}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scrim" onpointerdown={close}></div>
  <div class="box" role="dialog" aria-label="Quick jump" data-testid="quick-jump">
    <input
      bind:this={input}
      bind:value={query}
      onkeydown={keys}
      role="combobox"
      aria-expanded="true"
      aria-controls="quick-jump-list"
      aria-activedescendant={shown.length ? `quick-jump-${at}` : undefined}
      placeholder="Jump to a playlist or screen"
      autocomplete="off"
      spellcheck="false"
    />
    <ul id="quick-jump-list" role="listbox" bind:this={list}>
      {#each shown as item, i (i)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li id="quick-jump-{i}" role="option" aria-selected={i === at} onpointermove={() => (at = i)} onclick={() => choose(item)}>
          <Icon name={item.icon ?? 'disc'} size={16} /><span>{item.label}</span>
        </li>
      {:else}
        <li class="none">Nothing matches “{query}”</li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 30;
    background: rgb(0 0 0 / 0.4);
  }
  .box {
    position: fixed;
    z-index: 31;
    top: 14vh;
    left: 50%;
    width: min(480px, calc(100vw - 32px));
    translate: -50% 0;
    padding: var(--space-2);
    background: var(--surface-raised);
    border: 1px solid var(--border);
    border-radius: var(--radius-2);
    box-shadow: 0 24px 60px rgb(0 0 0 / 0.6);
    animation: enter-pop 140ms var(--ease);
  }
  input {
    width: 100%;
    height: 40px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-1);
    background: var(--surface);
    outline: none;
  }
  ul {
    max-height: min(340px, 50vh);
    margin: var(--space-2) 0 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 36px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-1);
  }
  li span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  li[aria-selected='true'] {
    background: var(--selected);
  }
  .none {
    color: var(--text-dim);
  }
</style>
