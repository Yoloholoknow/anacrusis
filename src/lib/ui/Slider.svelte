<!-- Seek and volume: click or drag, with a preview bubble under the pointer. -->
<script lang="ts">
  let {
    value, max, label, commit, input, cancel, preview, step = 1, disabled = false,
  }: {
    value: number; max: number; label: string;
    /** Called when the pointer is released, or per keypress. */
    commit: (value: number) => void;
    /** Called while dragging. */
    input?: (value: number) => void;
    /** A drag was taken away before it was released. */
    cancel?: () => void;
    preview?: (value: number) => string;
    step?: number;
    disabled?: boolean;
  } = $props();

  let track = $state<HTMLElement>();
  let dragging = $state<number | null>(null);
  let hover = $state<number | null>(null);

  const shown = $derived(dragging ?? value);
  const fraction = $derived(max > 0 ? Math.max(0, Math.min(1, shown / max)) : 0);
  const at = (event: PointerEvent) => {
    const box = track!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width)) * max;
  };

  function down(event: PointerEvent) {
    if (disabled || event.button !== 0) return;
    event.preventDefault();
    track!.setPointerCapture(event.pointerId);
    dragging = at(event);
    input?.(dragging);
  }
  function move(event: PointerEvent) {
    hover = disabled ? null : at(event);
    if (dragging === null) return;
    dragging = hover!;
    input?.(dragging);
  }
  function up() {
    if (dragging === null) return;
    commit(dragging);
    dragging = null;
  }
  function keys(event: KeyboardEvent) {
    const moves: Record<string, number> = { ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step, Home: -max, End: max };
    if (disabled || !(event.key in moves) || event.metaKey || event.ctrlKey) return;
    event.preventDefault();
    event.stopPropagation();
    commit(Math.max(0, Math.min(max, value + moves[event.key])));
  }
</script>

<div
  class={['slider', { dragging: dragging !== null, disabled }]}
  bind:this={track}
  role="slider"
  tabindex={disabled ? -1 : 0}
  aria-label={label}
  aria-valuemin="0"
  aria-valuemax={Math.round(max)}
  aria-valuenow={Math.round(shown)}
  aria-valuetext={preview?.(shown)}
  aria-disabled={disabled}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={() => { dragging = null; cancel?.(); }}
  onpointerleave={() => (hover = null)}
  onkeydown={keys}
>
  <div class="rail"><div class="fill" style:width="{fraction * 100}%"></div></div>
  <div class="knob" style:left="{fraction * 100}%"></div>
  {#if preview && (hover !== null || dragging !== null)}
    <output style:left="{Math.max(0, Math.min(1, (dragging ?? hover!) / (max || 1))) * 100}%">{preview(dragging ?? hover!)}</output>
  {/if}
</div>

<style>
  .slider {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    height: 16px;
    touch-action: none;
  }
  .rail {
    width: 100%;
    height: 4px;
    overflow: hidden;
    border-radius: 2px;
    background: var(--selected);
  }
  .fill {
    height: 100%;
    background: var(--text);
  }
  .slider:not(.disabled):hover .fill,
  .dragging .fill,
  .slider:focus-visible .fill {
    background: var(--accent);
  }
  .knob {
    position: absolute;
    width: 12px;
    height: 12px;
    margin-left: -6px;
    border-radius: 50%;
    background: var(--text);
    opacity: 0;
  }
  .slider:not(.disabled):hover .knob,
  .dragging .knob,
  .slider:focus-visible .knob {
    opacity: 1;
  }
  output {
    position: absolute;
    bottom: 20px;
    transform: translateX(-50%);
    padding: 2px var(--space-2);
    border-radius: var(--radius-1);
    background: var(--surface-raised);
    border: 1px solid var(--border);
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
</style>
