<!-- Time-synced lyrics. The parent calls frame() from its animation loop; only
     the lines being sung are touched per frame, scrolling is one transform. -->
<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { LyricLine } from '../backend/types';
  import {
    buildRows, clamp, currentRow, FILL_LEAD, LINE_LEAD, progress, splitBackground, springStep, toGroups,
  } from './timing';

  let { lines, romanize, onseek }: { lines: LyricLine[]; romanize: boolean; onseek: (seconds: number) => void } = $props();

  /** Where the current line sits, as a fraction of the height. */
  const ANCHOR = 0.3;

  const rows = $derived(
    buildRows(lines).map((row) => {
      if (row.kind === 'gap') return { ...row, groups: [], units: [], parts: [] };
      const shown = romanize && row.line.romanized ? row.line.romanized : row.line;
      const groups = toGroups(shown.words);
      return { ...row, groups, units: groups.flatMap((g) => g.units), parts: splitBackground(shown.text) };
    }),
  );

  let current = $state(-1);
  let live = $state<number[]>([]);
  let following = $state(true);
  let settled = $state(false);
  let viewport: HTMLElement;
  let content: HTMLElement;

  let spring = { value: 0, velocity: 0 };
  let placed = false;
  let tops: number[] = [];
  let heights: number[] = [];
  let viewHeight = 0;
  let spans: (HTMLElement[] | undefined)[] = [];
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');

  function measure() {
    const items = [...content.children] as HTMLElement[];
    tops = items.map((e) => e.offsetTop);
    heights = items.map((e) => e.offsetHeight);
    viewHeight = viewport.clientHeight;
    spans = [];
  }

  const targetFor = (i: number) => (tops[Math.max(0, i)] ?? 0) - viewHeight * ANCHOR;
  const limit = (y: number) => clamp(y, -viewHeight * ANCHOR, Math.max(0, (tops.at(-1) ?? 0) - viewHeight * ANCHOR));

  const draw = () => (content.style.transform = `translate3d(0, ${-spring.value}px, 0)`);

  /** `position` is the playback time in seconds, already corrected by the offset. */
  export function frame(position: number, dt: number): void {
    if (!content || tops.length !== rows.length) return;
    const index = currentRow(rows, position + LINE_LEAD);
    const time = position + FILL_LEAD;
    // The previous line or two may still be sung (overlaps, lead time).
    const sung: number[] = [];
    for (let i = Math.max(0, index - 3); i <= index; i++) if (i === index || time < rows[i].end) sung.push(i);
    if (index !== current) current = index;
    if (sung.length !== live.length || sung.some((v, k) => v !== live[k])) live = sung;

    for (const i of sung) {
      const row = rows[i];
      const elements = (spans[i] ??= [...(content.children[i]?.querySelectorAll<HTMLElement>('[data-unit]') ?? [])]);
      elements.forEach((element, k) => {
        let p: number;
        if (row.kind === 'gap') p = clamp(progress(row.start, row.end - LINE_LEAD, position) * elements.length - k, 0, 1);
        else {
          const unit = row.units[k];
          p = reduced.matches ? Number(time >= unit.start) : progress(unit.start, unit.end, time);
        }
        const value = p.toFixed(3);
        if (element.dataset.p !== value) {
          element.dataset.p = value;
          element.style.setProperty('--p', value);
        }
      });
    }

    if (!following) return;
    const target = targetFor(index);
    if (!placed || reduced.matches) spring = { value: target, velocity: 0 };
    else if (Math.abs(target - spring.value) < 0.3 && Math.abs(spring.velocity) < 2) {
      if (spring.value === target) return;
      spring = { value: target, velocity: 0 };
    } else spring = springStep(spring, target, dt);
    if (!placed) requestAnimationFrame(() => requestAnimationFrame(() => (settled = true)));
    placed = true;
    draw();
  }

  function scrollBy(delta: number) {
    following = false;
    spring = { value: limit(spring.value + delta), velocity: 0 };
    draw();
  }

  /** Follow playback again. */
  export function follow(): void {
    following = true;
  }

  const onwheel = (event: WheelEvent) => {
    event.preventDefault();
    if (event.deltaY) scrollBy(event.deltaY * (event.deltaMode === 1 ? 40 : 1));
  };

  const lineButtons = () => [...content.querySelectorAll<HTMLButtonElement>('button')];

  function onkeydown(event: KeyboardEvent) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (step) {
      event.preventDefault();
      const all = lineButtons();
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      if (at < 0) scrollBy(step * viewHeight * 0.15);
      else all[at + step]?.focus();
    }
  }

  /** Brings a keyboard-focused line into view. */
  function reveal(i: number) {
    const top = tops[i] - spring.value;
    if (top < 0 || top + heights[i] > viewHeight) scrollBy(top - viewHeight * ANCHOR);
  }

  function select(i: number) {
    following = true;
    onseek(rows[i].start);
  }

  /** The one line reachable with Tab; arrows move between lines from there. */
  const tabbable = $derived.by(() => {
    for (let i = Math.max(0, current); i < rows.length; i++) if (rows[i].kind === 'line') return i;
    return -1;
  });

  onMount(() => {
    const observer = new ResizeObserver(measure);
    observer.observe(viewport);
    observer.observe(content);
    viewport.addEventListener('wheel', onwheel, { passive: false });
    measure();
    return () => observer.disconnect();
  });

  $effect(() => {
    void rows;
    void tick().then(measure);
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="viewport" bind:this={viewport} {onkeydown} role="group" aria-label="Lyrics" data-testid="lyric-scroller">
  <ol bind:this={content} class={{ browsing: !following, settled }}>
    {#each rows as row, i (i)}
      <li
        class={[row.kind, { current: i === current, past: i < current, live: live.includes(i) }]}
        data-distance={Math.min(Math.abs(i - Math.max(0, current)), 8)}
        data-testid={row.kind === 'line' ? 'lyric-line' : 'interlude'}
      >
        {#if row.kind === 'gap'}
          <span class="dots" role="img" aria-label="Instrumental break">
            <i data-unit></i><i data-unit></i><i data-unit></i>
          </span>
        {:else}
          <button
            tabindex={i === tabbable ? 0 : -1}
            aria-current={i === current ? 'true' : undefined}
            onclick={() => select(i)}
            onfocus={(e) => e.currentTarget.matches(':focus-visible') && reveal(i)}
          >
            {#if row.groups.length}
              {#each row.groups as group, g (g)}<span class={['word', { bg: group.background }]}
                  >{#each group.units as unit, u (u)}<span class="unit" data-unit>{unit.text}</span>{/each}</span
                >{group.space ? ' ' : ''}{/each}
            {:else}
              {#each row.parts as part, k (k)}<span class={{ bg: part.background }}>{part.text}</span>{/each}
            {/if}
          </button>
        {/if}
      </li>
    {/each}
  </ol>
</div>
{#if !following}
  <button class="back" onclick={follow} data-testid="back-to-current">Back to current</button>
{/if}

<style>
  .viewport {
    position: absolute;
    inset: 0;
    overflow: hidden;
    overflow: clip;
    -webkit-mask-image: linear-gradient(transparent, #000 12%, #000 80%, transparent);
    mask-image: linear-gradient(transparent, #000 12%, #000 80%, transparent);
  }
  ol {
    position: relative;
    margin: 0;
    padding: 0 var(--space-5) 0 0;
    list-style: none;
    will-change: transform;
    font-size: var(--lyric-size);
    font-weight: 800;
    line-height: 1.2;
    letter-spacing: -0.02em;
  }
  li {
    opacity: 0.3;
    transform: scale(0.88);
    transform-origin: left center;
    transition: opacity 0.28s var(--ease), transform 0.5s var(--ease), filter 0.4s var(--ease);
  }
  /* The first placement is not a change; show it as it is. */
  ol:not(.settled) li {
    transition: none;
  }
  li[data-distance='1'] { filter: blur(0.6px); opacity: 0.34; }
  li[data-distance='2'] { filter: blur(1.2px); opacity: 0.3; }
  li[data-distance='3'] { filter: blur(1.8px); opacity: 0.27; }
  li[data-distance='4'],
  li[data-distance='5'],
  li[data-distance='6'],
  li[data-distance='7'],
  li[data-distance='8'] { filter: blur(2.4px); opacity: 0.22; }
  /* Sung lines fall further back than the ones still to come. */
  li.past:not(.live) { opacity: 0.2; }
  li.current,
  li.live {
    opacity: 1;
    transform: none;
    filter: none;
  }
  ol.browsing li:not(.current, .live) {
    filter: none;
    opacity: 0.5;
  }
  button {
    display: block;
    width: 100%;
    padding: 0.34em var(--space-3);
    border: 0;
    border-radius: var(--radius-3);
    background: none;
    font: inherit;
    letter-spacing: inherit;
    text-align: left;
    /* A wrapped line breaks evenly, never leaving one word alone. */
    text-wrap: balance;
    line-height: 1.16;
    color: #fff;
    cursor: pointer;
    overflow-wrap: anywhere;
    transition: background-color var(--fast);
  }
  button:focus-visible {
    outline-offset: -2px;
  }
  li:focus-within:not(.current, .live) {
    filter: none;
    opacity: 0.75;
  }
  button:hover {
    background: rgb(255 255 255 / 0.07);
  }
  li:hover {
    filter: none;
  }
  li:not(.current, .live):hover {
    opacity: 0.75;
  }
  .word {
    display: inline-block;
    white-space: nowrap;
  }
  .unit {
    display: inline-block;
    white-space: pre;
    padding: 0.08em 0;
    margin: -0.08em 0;
    transition: transform 0.5s var(--ease);
  }
  .bg {
    font-size: 0.62em;
    font-weight: 650;
    opacity: 0.8;
  }
  /* The sweep: a soft edge that travels from just before the unit to just past it. */
  li.live .unit {
    color: transparent;
    -webkit-text-fill-color: transparent;
    background-image: linear-gradient(
      90deg,
      #fff calc(var(--p, 0) * (100% + 0.7em) - 0.7em),
      rgb(255 255 255 / 0.46) calc(var(--p, 0) * (100% + 0.7em))
    );
    -webkit-background-clip: text;
    background-clip: text;
    /* Each word lifts a little as it is sung. */
    transform: translateY(calc(var(--p, 0) * -0.05em));
    transition: none;
  }
  .gap {
    padding: 0.28em var(--space-3);
    height: 1.4em;
    opacity: 0;
  }
  .gap.current {
    opacity: 1;
  }
  li.gap:not(.current) {
    opacity: 0;
  }
  /* During a break the line about to be sung takes the stage, not yet lit. */
  li.gap.current + li:not(.live) {
    filter: none;
    opacity: 1;
    transform: none;
  }
  li.gap.current + li:not(.live) button {
    color: rgb(255 255 255 / 0.64);
  }
  .dots {
    display: flex;
    align-items: center;
    gap: 0.22em;
    height: 100%;
    width: max-content;
    animation: breathe 2.4s ease-in-out infinite;
  }
  .dots i {
    width: 0.3em;
    height: 0.3em;
    border-radius: 50%;
    background: #fff;
    opacity: calc(0.25 + 0.75 * var(--p, 0));
    transform: scale(calc(0.85 + 0.15 * var(--p, 0)));
  }
  @keyframes breathe {
    50% { transform: scale(1.1); }
  }
  .back {
    position: absolute;
    bottom: var(--space-4);
    left: 50%;
    translate: -50% 0;
    width: auto;
    padding: var(--space-2) var(--space-4);
    border: 1px solid rgb(255 255 255 / 0.2);
    border-radius: 999px;
    background: rgb(30 32 42 / 0.85);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    font-size: var(--text-m);
    font-weight: 600;
    letter-spacing: 0;
    white-space: nowrap;
  }
  .back:hover {
    background: rgb(52 55 70 / 0.95);
  }
  @media (prefers-reduced-motion: reduce) {
    li {
      filter: none !important;
      transform: none;
    }
    .dots {
      animation: none;
    }
    li.live .unit {
      transform: none;
    }
  }
</style>
