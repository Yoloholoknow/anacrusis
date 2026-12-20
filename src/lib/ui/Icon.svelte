<!-- The app's own icon set, drawn on a 24px grid. -->
<script lang="ts" module>
  const STROKE: Record<string, string> = {
    home: 'M4 11l8-7 8 7M6 10v10h4v-6h4v6h4V10',
    search: 'M11 18a7 7 0 100-14 7 7 0 000 14zM16 16l4.5 4.5',
    queue: 'M4 6h16M4 11h16M4 16h9M17 14v6M14 17h6',
    list: 'M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01',
    plus: 'M12 5v14M5 12h14',
    close: 'M6 6l12 12M18 6L6 18',
    back: 'M15 5l-7 7 7 7',
    forward: 'M9 5l7 7-7 7',
    shuffle: 'M3 7h3c5 0 7 10 12 10h3M3 17h3c5 0 7-10 12-10h3M18 4l3 3-3 3M18 14l3 3-3 3',
    repeat: 'M17 3l3 3-3 3M20 6H8a4 4 0 00-4 4v1M7 21l-3-3 3-3M4 18h12a4 4 0 004-4v-1',
    heart: 'M12 20s-8-4.6-8-10.4C4 6.6 6.2 5 8.4 5c1.6 0 2.9.9 3.6 2.2C12.7 5.9 14 5 15.6 5 17.800 5 20 6.6 20 9.6 20 15.400 12 20 12 20z',
    person: 'M12 12a4 4 0 100-8 4 4 0 000 8zM4.500 20c.8-3.6 3.9-5.5 7.500-5.5s6.700 1.900 7.500 5.500',
    disc: 'M12 21a9 9 0 100-18 9 9 0 000 18zM12 14.5a2.500 2.500 0 100-5 2.500 2.500 0 000 5z',
    trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
    pencil: 'M4 20l1-4L16 5l3 3L8 19zM14 7l3 3',
    pin: 'M9 4h6l-1 6 3 4H7l3-4zM12 14v6',
    volume: 'M4 9h4l5-4v14l-5-4H4zM16.500 9a4 4 0 010 6M19 6.500a8 8 0 010 11',
    quiet: 'M4 9h4l5-4v14l-5-4H4zM16.500 9a4 4 0 010 6',
    mute: 'M4 9h4l5-4v14l-5-4H4zM16.500 9.500l5 5M21.500 9.500l-5 5',
    devices: 'M4 16V6h12M2 19h10M15 9h6v11h-6z',
    speaker: 'M7 3h10v18H7zM12 17a3 3 0 100-6 3 3 0 000 6zM12 7h.01',
    computer: 'M5 16V6h14v10M2.500 19h19',
    smartphone: 'M8 3h8v18H8zM11 18h2',
    tv: 'M3 5h18v12H3zM8 21h8',
    lyrics: 'M5 4h14v12H11l-5 4v-4H5zM9 8.500h6M9 12h4',
    panel: 'M3 5h18v14H3zM15 5v14',
    settings: 'M4 7h10M18 7h2M4 17h4M12 17h8M16 9.500a2.500 2.500 0 100-5 2.500 2.500 0 000 5zM10 19.500a2.500 2.500 0 100-5 2.500 2.500 0 000 5z',
    check: 'M5 12.500l4.500 4.500L19 7',
    expand: 'M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7',
    collapse: 'M20 10h-6V4M14 10l7-7M4 14h6v6M10 14l-7 7',
    offline: 'M3 9c5-4.500 13-4.500 18 0M6.500 13c3-2.700 8-2.700 11 0M12 18h.01M4 4l16 16',
  };
  const FILL: Record<string, string> = {
    play: 'M8 5.500v13a1 1 0 001.500.87l10.500-6.500a1 1 0 000-1.740L9.500 4.630A1 1 0 008 5.500z',
    pause: 'M7 5h3.500v14H7zM13.500 5H17v14h-3.500z',
    next: 'M5 6v12l10-6zM16 5h3v14h-3z',
    previous: 'M19 6v12L9 12zM5 5h3v14H5z',
    more: 'M6 12a1.700 1.700 0 11-3.400 0 1.700 1.700 0 013.400 0zM13.700 12a1.700 1.700 0 11-3.400 0 1.700 1.700 0 013.400 0zM21.400 12a1.700 1.700 0 11-3.400 0 1.700 1.700 0 013.400 0z',
    'heart-fill': STROKE.heart,
    spark: 'M12 2l2.200 6.800L21 11l-6.800 2.200L12 20l-2.200-6.800L3 11l6.800-2.200z',
  };
</script>

<script lang="ts">
  let { name, size = 18 }: { name: string; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
  {#if name in FILL}
    <path d={FILL[name]} fill="currentColor" />
  {:else}
    <path d={STROKE[name] ?? STROKE.disc} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
  {/if}
</svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
