<!-- The one context menu. Submenus replace the list, with a way back. -->
<script lang="ts">
  import { tick } from 'svelte';
  import { app, type MenuItem } from '../app.svelte';
  import Icon from './Icon.svelte';

  let element = $state<HTMLElement>();
  let stack = $state.raw<{ title: string; items: MenuItem[] }[]>([]);
  let at = $state({ x: 0, y: 0 });
  let opener: Element | null = null;

  const items = $derived(stack.at(-1)?.items ?? app.menu?.items ?? []);

  $effect(() => {
    if (app.menu) {
      stack = [];
      opener ??= document.activeElement;
    } else if (opener) {
      // Give the keyboard back to where it was, unless something else took it.
      if (document.activeElement === document.body && opener instanceof HTMLElement) opener.focus({ preventScroll: true });
      opener = null;
    }
  });

  // Keep it inside the window.
  $effect(() => {
    void items;
    const menu = app.menu;
    if (!menu) return;
    at = { x: menu.x, y: menu.y };
    void tick().then(() => {
      if (!element) return;
      const { offsetWidth: w, offsetHeight: h } = element;
      at = { x: Math.max(8, Math.min(menu.x, innerWidth - w - 8)), y: Math.max(8, Math.min(menu.y, innerHeight - h - 8)) };
      element.querySelector<HTMLElement>('[role=menuitem]:not(:disabled)')?.focus({ preventScroll: true });
    });
  });

  function choose(item: MenuItem) {
    if (item.submenu) {
      stack = [...stack, { title: item.label, items: item.submenu() }];
      return;
    }
    app.menu = null;
    item.run?.();
  }

  // Disabled entries and the title make button positions differ from item positions.
  const focused = (): MenuItem | undefined => items[Number((document.activeElement as HTMLElement | null)?.dataset.index ?? -1)];

  function keys(event: KeyboardEvent) {
    const buttons = [...element!.querySelectorAll<HTMLElement>('button:not(:disabled)')];
    const i = buttons.indexOf(document.activeElement as HTMLElement);
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    if (step) buttons[(i + step + buttons.length) % buttons.length]?.focus();
    else if (event.key === 'Escape' || event.key === 'ArrowLeft') {
      if (stack.length) stack = stack.slice(0, -1);
      else if (event.key === 'Escape') app.menu = null;
    } else if (event.key === 'ArrowRight' && focused()?.submenu) choose(focused()!);
    else if (event.key === 'Tab') app.menu = null;
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<svelte:window onresize={() => (app.menu = null)} onblur={() => (app.menu = null)} />

{#if app.menu}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scrim" onpointerdown={() => (app.menu = null)} oncontextmenu={(e) => (e.preventDefault(), (app.menu = null))}></div>
  <div class="menu" role="menu" tabindex="-1" data-testid="menu" bind:this={element} onkeydown={keys} style:left="{at.x}px" style:top="{at.y}px">
    {#if stack.length}
      <button class="title" onclick={() => (stack = stack.slice(0, -1))}><Icon name="back" size={14} />{stack.at(-1)!.title}</button>
    {/if}
    {#each items as item, i (i)}
      {#if item.separate}<hr />{/if}
      <button role="menuitem" data-index={i} class={{ danger: item.danger }} disabled={item.disabled} onclick={() => choose(item)}>
        <Icon name={item.icon ?? 'disc'} size={16} />
        <span>{item.label}</span>
        {#if item.submenu}<Icon name="forward" size={14} />{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 20;
  }
  .menu {
    position: fixed;
    z-index: 21;
    width: 240px;
    max-height: min(420px, calc(100vh - 16px));
    overflow: auto;
    padding: var(--space-1);
    background: var(--surface-raised);
    border: 1px solid var(--border);
    border-radius: var(--radius-2);
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.55);
    transform-origin: top left;
    animation: enter-pop 140ms var(--ease);
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 32px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-1);
    background: none;
    text-align: left;
    outline: none;
  }
  button span {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--selected);
  }
  button:disabled {
    opacity: 0.4;
  }
  .danger {
    color: var(--danger);
  }
  .title {
    color: var(--text-dim);
    font-size: var(--text-s);
  }
  hr {
    margin: var(--space-1) var(--space-2);
    border: 0;
    border-top: 1px solid var(--border);
  }
</style>
