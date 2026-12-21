<!--
  The track table. Only the rows on screen exist, so 10,000 songs cost the same
  as ten. Click selects, double-click or Enter plays, right-click opens actions.
  In an editable playlist rows can be dragged (or Alt+arrows) to reorder.
-->
<script lang="ts">
  import { app, navigate } from '../app.svelte';
  import { actionable, addToQueue, choosePlaylist, isLiked, openMenu, openMenuAt, removeFromPlaylist, reorder, toggleLike, trackMenu } from '../actions';
  import type { Playlist, Track, Uri } from '../backend/types';
  import { clock, names } from '../format';
  import Cover from './Cover.svelte';
  import Icon from './Icon.svelte';

  let {
    tracks, play, label, indices = null, contextUri = null, playlist = null, sortable = false,
    showAlbum = true, showArt = true, header = true, onrange,
  }: {
    tracks: (Track | undefined)[];
    /** Plays the track at this position in `tracks`. */
    play: (index: number) => void;
    label: string;
    /** The positions to show, when filtered. */
    indices?: number[] | null;
    contextUri?: Uri | null;
    playlist?: Playlist | null;
    sortable?: boolean;
    showAlbum?: boolean;
    showArt?: boolean;
    header?: boolean;
    /** Rows now on screen, for loading more. */
    onrange?: (from: number, to: number) => void;
  } = $props();

  const ROW = 52;
  const OVERSCAN = 10;
  let body = $state<HTMLElement>();
  let range = $state({ from: 0, to: 40 });
  let selected = $state(-1);
  let drag = $state<{ from: number; to: number; startY: number; active: boolean } | null>(null);
  let suppressClick = false;

  const length = $derived(indices ? indices.length : tracks.length);
  const rows = $derived(
    Array.from({ length: Math.max(0, Math.min(range.to, length) - range.from) }, (_, k) => {
      const at = range.from + k;
      const index = indices ? indices[at] : at;
      return { at, index, track: tracks[index] };
    }),
  );
  const playback = $derived(app.snapshot!.playback);
  const playingUri = $derived(playback.track?.uri);
  // The same song twice in a list: light up the one in the context that is playing.
  const here = $derived(!contextUri || playback.contextUri === contextUri);
  const canSort = $derived(sortable && !!playlist?.editable && !indices);
  const optionId = (at: number) => `${label.replace(/\W+/g, '-')}-row-${at}`;

  $effect(() => {
    if (!body) return;
    const scroller = body.closest<HTMLElement>('[data-scroller]')!;
    const measure = () => {
      const offset = scroller.getBoundingClientRect().top - body!.getBoundingClientRect().top;
      const from = Math.max(0, Math.floor(offset / ROW) - OVERSCAN);
      const to = Math.max(0, Math.ceil((offset + scroller.clientHeight) / ROW) + OVERSCAN);
      if (from !== range.from || to !== range.to) range = { from, to };
    };
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    observer.observe(body);
    observer.observe(scroller.firstElementChild!);
    scroller.addEventListener('scroll', measure, { passive: true });
    measure();
    return () => {
      observer.disconnect();
      scroller.removeEventListener('scroll', measure);
    };
  });

  $effect(() => {
    onrange?.(range.from, Math.min(range.to, length));
  });

  const start = (index: number) => {
    if (tracks[index]?.playable) play(index);
  };
  const menu = (index: number) => trackMenu(tracks[index]!, () => play(index), playlist);

  function reveal(at: number) {
    const scroller = body!.closest<HTMLElement>('[data-scroller]')!;
    const top = body!.getBoundingClientRect().top + at * ROW;
    const box = scroller.getBoundingClientRect();
    const above = box.top + 88; // the top bar and the sticky header
    if (top < above) scroller.scrollTop -= above - top;
    else if (top + ROW > box.bottom) scroller.scrollTop += top + ROW - box.bottom;
  }

  /** spot-tui's keys for the selected song: A, Q, ⇧L, V and ⇧V. */
  function rowKey(event: KeyboardEvent, track: Track): boolean {
    const key = event.key.toLowerCase();
    if (key === 'a') choosePlaylist(track, document.getElementById(optionId(selected)) ?? body);
    else if (key === 'q' && !event.shiftKey && app.route.view !== 'queue') void addToQueue(track);
    else if (key === 'l' && event.shiftKey) void toggleLike(track);
    else if (key === 'v') {
      const uri = event.shiftKey ? track.artists[0]?.uri : track.album.uri;
      if (!uri) return false;
      navigate(event.shiftKey ? 'artist' : 'album', uri);
    } else return false;
    return true;
  }

  function keys(event: KeyboardEvent) {
    // Buttons inside a row keep their own keys.
    if ((event.target as Element).closest('button') || !length) return;
    const page = 10;
    const moves: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page, Home: -length, End: length };
    const index = selected < 0 ? -1 : indices ? indices[selected] : selected;
    const track = index < 0 ? undefined : tracks[index];
    if (event.altKey && canSort && (event.key === 'ArrowUp' || event.key === 'ArrowDown') && track) {
      const to = selected + moves[event.key];
      if (to >= 0 && to < length) {
        void reorder(playlist!.uri, selected, to);
        selected = to;
        reveal(to);
      }
    } else if (event.key in moves && !event.metaKey && !event.ctrlKey) {
      selected = Math.max(0, Math.min(length - 1, selected + moves[event.key]));
      reveal(selected);
    } else if (event.key === 'Enter' && track) start(index);
    else if (track && (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'))) {
      openMenuAt(document.getElementById(optionId(selected)) ?? body!, menu(index));
    } else if (track && playlist?.editable && (event.key === 'Delete' || event.key === 'Backspace')) {
      void removeFromPlaylist(playlist, track);
    } else if (track && actionable(track.uri) && !event.metaKey && !event.ctrlKey && !event.altKey && rowKey(event, track)) {
      // Handled by the song actions below.
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  // Pointer events, not HTML5 drag and drop: that one is unreliable inside Tauri.
  function down(event: PointerEvent, at: number) {
    suppressClick = false;
    if (!canSort || event.button !== 0 || (event.target as Element).closest('button, a')) return;
    drag = { from: at, to: at, startY: event.clientY, active: false };
  }
  function move(event: PointerEvent) {
    if (!drag) return;
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 5) return;
      drag.active = true;
      body!.setPointerCapture(event.pointerId);
    }
    const scroller = body!.closest<HTMLElement>('[data-scroller]')!;
    const box = scroller.getBoundingClientRect();
    if (event.clientY < box.top + 96) scroller.scrollTop -= 16;
    else if (event.clientY > box.bottom - 40) scroller.scrollTop += 16;
    const slot = Math.max(0, Math.min(length, Math.round((event.clientY - body!.getBoundingClientRect().top) / ROW)));
    drag.to = slot > drag.from ? slot - 1 : slot;
  }
  function up() {
    if (drag?.active) {
      suppressClick = true;
      if (drag.to !== drag.from) {
        void reorder(playlist!.uri, drag.from, drag.to);
        selected = drag.to;
      }
      body!.focus({ preventScroll: true });
    }
    drag = null;
  }
  const dropLine = $derived(drag?.active ? (drag.to > drag.from ? drag.to + 1 : drag.to) * ROW : null);
</script>

<svelte:window onpointerup={up} onpointercancel={() => (drag = null)} />

<div class={['tracks', { 'no-album': !showAlbum }]} data-testid="tracks">
  {#if header}
    <div class="head row" aria-hidden="true">
      <span class="num">#</span>
      <span>Title</span>
      <span class="artist">Artist</span>
      {#if showAlbum}<span class="album">Album</span>{/if}
      <span></span>
      <span class="time">Time</span>
      <span></span>
    </div>
  {/if}
  <div
    class={['body', { dragging: drag?.active }]}
    bind:this={body}
    role="listbox"
    tabindex="0"
    aria-label={label}
    aria-activedescendant={selected >= range.from && selected < range.to ? optionId(selected) : undefined}
    style:height="{length * ROW}px"
    onkeydown={keys}
    onfocus={() => selected < 0 && body!.matches(':focus-visible') && (selected = 0)}
    onpointermove={move}
  >
    {#each rows as { at, index, track } (at)}
      {#if track}
        {const current = $derived(track.uri === playingUri && here)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id={optionId(at)}
          class={['row', 'item', { selected: selected === at, current, off: !track.playable, lifted: drag?.active && drag.from === at }]}
          role="option"
          tabindex="-1"
          aria-selected={selected === at}
          aria-label="{track.title}, {names(track.artists)}"
          data-testid="track-row"
          style:top="{at * ROW}px"
          onclick={() => { if (!suppressClick) { selected = at; body!.focus({ preventScroll: true }); } }}
          ondblclick={(e) => !(e.target as Element).closest('button') && start(index)}
          oncontextmenu={(e) => { selected = at; body!.focus({ preventScroll: true }); openMenu(e, menu(index)); }}
          onpointerdown={(e) => down(e, at)}
        >
          <span class="num">
            {#if current}
              <span class={['eq', { still: !playback.position.playing }]} data-testid="playing-indicator"><i></i><i></i><i></i></span>
            {:else}
              <span class="n">{index + 1}</span>
            {/if}
            <button class="hover-play" tabindex="-1" aria-label="Play {track.title}" disabled={!track.playable} onclick={(e) => (e.stopPropagation(), start(index))}>
              <Icon name="play" size={14} />
            </button>
          </span>
          <span class="title">
            {#if showArt}<span class="thumb"><Cover src={track.coverUrl} /></span>{/if}
            <span class="stack">
              <span class="headline">
                <span class="name" title={track.title}>{track.title}</span>
                {#if track.explicit}<abbr title="Explicit">E</abbr>{/if}
                {#if !track.playable}<span class="unavailable">Unavailable</span>{/if}
              </span>
              <span class="by">{names(track.artists)}</span>
            </span>
          </span>
          <!-- One run of text, so several names truncate as one. Buttons cannot
               be inline; the keyboard reaches these through the row menu. -->
          <span class="artist">
            {#each track.artists as artist, i (i)}{i ? ', ' : ''}<!-- svelte-ignore a11y_click_events_have_key_events
              --><span class="link name-link" role="link" tabindex="-1" onclick={(e) => (e.stopPropagation(), artist.uri && navigate('artist', artist.uri))}>{artist.name}</span>{/each}
          </span>
          {#if showAlbum}
            <span class="album"><button class="link" tabindex="-1" title={track.album.name} onclick={(e) => (e.stopPropagation(), track.album.uri && navigate('album', track.album.uri))}>{track.album.name}</button></span>
          {/if}
          <span class="tools">
            <button class="icon quiet" tabindex="-1" aria-label="Add to queue" title="Add to queue" disabled={!track.playable} onclick={(e) => (e.stopPropagation(), addToQueue(track))}>
              <Icon name="queue" size={16} />
            </button>
            <button class={['icon', isLiked(track) ? 'on' : 'quiet']} tabindex="-1" disabled={!actionable(track.uri)} aria-label={isLiked(track) ? 'Unlike' : 'Like'} aria-pressed={isLiked(track)} title={isLiked(track) ? 'Remove from Liked Songs' : 'Add to Liked Songs'} onclick={(e) => (e.stopPropagation(), toggleLike(track))}>
              <Icon name={isLiked(track) ? 'heart-fill' : 'heart'} size={16} />
            </button>
          </span>
          <span class="time">{track.durationMs ? clock(track.durationMs) : '–'}</span>
          <span>
            <button class="icon quiet" tabindex="-1" aria-label="More actions" title="More" disabled={!actionable(track.uri)} onclick={(e) => (e.stopPropagation(), (selected = at), openMenuAt(e.currentTarget, menu(index)))}>
              <Icon name="more" size={16} />
            </button>
          </span>
        </div>
      {:else}
        <div class="row item ghost" style:top="{at * ROW}px" aria-hidden="true">
          <span class="num">{index + 1}</span><span><i style:width="45%"></i></span><span class="artist"><i style:width="55%"></i></span>
        </div>
      {/if}
    {/each}
    {#if dropLine !== null}<div class="drop" style:top="{dropLine - 1}px"></div>{/if}
  </div>
</div>

<style>
  .tracks {
    container-type: inline-size;
  }
  .row {
    display: grid;
    grid-template-columns: 40px minmax(0, 4fr) minmax(0, 2.4fr) minmax(0, 2.6fr) 64px 48px 32px;
    align-items: center;
    column-gap: var(--space-3);
    padding: 0 var(--space-2);
  }
  .no-album .row {
    grid-template-columns: 40px minmax(0, 4fr) minmax(0, 2.4fr) 64px 48px 32px;
  }
  .head {
    position: sticky;
    top: var(--topbar-height);
    z-index: 2;
    height: 32px;
    margin-bottom: var(--space-1);
    background: var(--head-bg, transparent);
    border-bottom: 1px solid var(--border);
    color: var(--text-faint);
    font-size: var(--text-s);
  }
  :global(.scrolled) .head {
    background: var(--bg);
  }
  .body {
    position: relative;
    outline: none;
  }
  .body:focus-visible .selected {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .item {
    position: absolute;
    left: 0;
    right: 0;
    height: 52px;
    border-radius: var(--radius-2);
    color: var(--text-dim);
  }
  .item:hover {
    background: var(--hover);
  }
  .item.selected {
    background: var(--accent-soft);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .dragging .item {
    cursor: grabbing;
  }
  .lifted {
    opacity: 0.45;
  }
  .drop {
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--accent);
    pointer-events: none;
  }
  .num {
    position: relative;
    display: flex;
    justify-content: center;
    font-variant-numeric: tabular-nums;
  }
  .hover-play {
    position: absolute;
    inset: -4px 4px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: var(--radius-1);
    background: none;
    color: var(--text);
    opacity: 0;
  }
  .item:hover .hover-play {
    opacity: 1;
  }
  .item:hover .hover-play:disabled {
    opacity: 0;
  }
  .item:hover .num > :not(button) {
    visibility: hidden;
  }
  .title {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }
  .thumb {
    width: 40px;
    flex: none;
  }
  .stack {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name,
  .by,
  .artist,
  .album,
  button.link {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name {
    color: var(--text);
  }
  /* Badges sit beside the title, which gives way to them. */
  .headline {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }
  .by {
    display: none;
    font-size: var(--text-s);
  }
  .unavailable {
    flex: none;
    font-size: var(--text-s);
  }
  .name-link {
    cursor: pointer;
  }
  abbr {
    flex: none;
    padding: 0 4px;
    border-radius: 2px;
    background: var(--selected);
    font-size: 9px;
    font-weight: 700;
    text-decoration: none;
  }
  .link {
    max-width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    vertical-align: bottom;
  }
  .link:hover {
    color: var(--text);
    text-decoration: underline;
  }
  .tools {
    display: flex;
    justify-content: flex-end;
  }
  .quiet {
    opacity: 0;
  }
  .item:hover .quiet,
  .item.selected .quiet,
  .quiet:focus-visible {
    opacity: 1;
  }
  .time {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .current .name {
    color: var(--accent);
    font-weight: 600;
  }
  .off .title,
  .off .artist,
  .off .album {
    opacity: 0.45;
  }
  .ghost i {
    display: block;
    height: 12px;
    border-radius: var(--radius-1);
    background: var(--surface-raised);
  }
  @container (max-width: 760px) {
    .row,
    .no-album .row {
      grid-template-columns: 32px minmax(0, 3fr) minmax(0, 2fr) 64px 40px 32px;
    }
    .album {
      display: none;
    }
  }
  @container (max-width: 560px) {
    .row,
    .no-album .row {
      grid-template-columns: 24px minmax(0, 1fr) 32px 40px 32px;
      column-gap: var(--space-2);
    }
    /* Queueing is still in the row menu. */
    .tools button:first-child {
      display: none;
    }
    .artist {
      display: none;
    }
    .by {
      display: block;
    }
    /* No room beside the title here; the dimmed row says it. */
    .unavailable {
      display: none;
    }
  }
</style>
