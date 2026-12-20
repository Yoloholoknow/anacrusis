<!-- The words, over the song's clip or colours. In the window it sits between the
     sidebars; full screen it brings its own cover and transport. -->
<script lang="ts">
  import type { Uri } from '../backend/types';
  import { onMount } from 'svelte';
  import { app, backend, positionAt, report } from '../app.svelte';
  import type { Canvas } from '../backend/types';
  import { panel } from '../shell/panel.svelte';
  import { enterImmersive, exitImmersive, screen, toggleCanvas } from '../shell/screen.svelte';
  import { leave } from '../shortcuts';
  import Icon from '../ui/Icon.svelte';
  import Backdrop from './Backdrop.svelte';
  import LyricLines from './LyricLines.svelte';
  import Link from '../ui/Link.svelte';
  import { advanceClock, clamp } from './timing';

  const SOURCES: Record<string, string> = {
    spicy: 'Spicy Lyrics', lrclib: 'LRCLIB', ytmusic: 'YouTube Music', spotify: 'Spotify',
    netease: 'NetEase Cloud Music', kugou: 'Kugou', unison: 'Unison', amll: 'AMLL TTML DB',
  };
  const SITES: Record<string, string> = {
    spicy: 'https://spicylyrics.org', lrclib: 'https://lrclib.net', ytmusic: 'https://music.youtube.com',
    netease: 'https://music.163.com', kugou: 'https://www.kugou.com', unison: 'https://unison.betterlyrics.org',
    amll: 'https://github.com/amll-dev/amll-ttml-db',
  };
  const OFFSET_STEP = 100;

  const playback = $derived(app.snapshot!.playback);
  const track = $derived(playback.track);
  const sheet = $derived(app.snapshot!.lyrics);
  const romanize = $derived(app.snapshot!.settings.romanize);
  // Between a track change and its lyrics arriving, show loading, not the old sheet.
  const lyrics = $derived(
    !track ? { kind: 'none' as const } : sheet.trackUri === track.uri ? sheet.lyrics : { kind: 'loading' as const },
  );
  const source = $derived(
    lyrics.kind === 'synced' || lyrics.kind === 'plain' ? (lyrics.credit ?? SOURCES[lyrics.source.toLowerCase()] ?? lyrics.source) : null,
  );
  const site = $derived(lyrics.kind === 'synced' || lyrics.kind === 'plain' ? SITES[lyrics.source.toLowerCase()] : undefined);
  const duration = $derived((track?.durationMs ?? 0) / 1000);

  const immersive = $derived(screen.immersive);
  const uri = $derived(track?.uri ?? null);
  const online = $derived(app.snapshot!.connection.state === 'online');
  let found = $state.raw<{ uri: Uri; canvas: Canvas | null } | null>(null);
  /** A clip that would not load is not tried again while this view is open. */
  let broken = $state<string | null>(null);
  $effect(() => {
    const wanted = uri;
    if (!wanted || !online) return;
    let stale = false;
    backend
      .getCanvas(wanted)
      .then((canvas) => !stale && (found = { uri: wanted, canvas }))
      .catch(() => {});
    return () => (stale = true);
  });
  const available = $derived(found && found.uri === uri && found.canvas && found.canvas.url !== broken ? found.canvas : null);
  const clip = $derived(screen.canvas ? available : null);

  // Full screen, the controls get out of the way until the pointer moves.
  const IDLE_MS = 3000;
  let idle = $state(false);
  let timer: ReturnType<typeof setTimeout>;
  function wake() {
    idle = false;
    clearTimeout(timer);
    if (immersive) timer = setTimeout(() => (idle = true), IDLE_MS);
  }
  $effect(() => {
    void immersive;
    wake();
    return () => clearTimeout(timer);
  });

  let section: HTMLElement;
  let lines = $state<LyricLines>();
  let seekBar = $state<HTMLInputElement>();
  let elapsed = $state(0);
  // The track a seek-bar drag started on; the bar holds still while it is set.
  let scrub: Uri | null = null;
  let shown: number | null = null;
  let shownTrack: Uri | null = null;
  // The offset being written, so quick clicks add up before the engine answers.
  let pending = $state<{ uri: Uri; ms: number } | null>(null);
  const offset = $derived(pending && pending.uri === sheet.trackUri ? pending.ms : sheet.offsetMs);

  onMount(() => {
    let handle = 0;
    let last = performance.now();
    const loop = (now: number) => {
      const dt = clamp((now - last) / 1000, 0, 0.1);
      last = now;
      const { position, track } = app.snapshot!.playback;
      if ((track?.uri ?? null) !== shownTrack) {
        shownTrack = track?.uri ?? null;
        shown = null;
      }
      const length = (track?.durationMs ?? 0) / 1000;
      shown = advanceClock(shown, Math.min(length, positionAt(position) / 1000), position.playing, dt);
      lines?.frame(shown - offset / 1000, dt);
      if (seekBar && scrub === null) showTime(Math.min(shown, length));
      handle = requestAnimationFrame(loop);
    };
    handle = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(handle);
  });

  function showTime(seconds: number) {
    seekBar!.value = String(seconds);
    seekBar!.style.setProperty('--fill', `${duration ? (seconds / duration) * 100 : 0}%`);
    if (Math.floor(seconds) !== elapsed) elapsed = Math.floor(seconds);
  }

  const time = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
  const seek = (seconds: number) => backend.seek(Math.round(clamp(seconds, 0, duration) * 1000)).catch(report);
  const toggle = () => (playback.position.playing ? backend.pause() : backend.resume()).catch(report);
  function commitSeek(to: number) {
    // A drag begun on the previous song must not seek this one.
    if (scrub !== null && scrub !== shownTrack) return void (scrub = null);
    lines?.follow();
    seek(to).finally(() => (scrub = null));
  }

  // A drag that ends where it began fires no `change`; let the bar move again.
  const releaseSeek = () => setTimeout(() => (scrub = null));

  /** Arrow keys on the seek bar jump as far as they do elsewhere. */
  function onseekkey(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const step = { ArrowLeft: -5, ArrowDown: -5, ArrowRight: 5, ArrowUp: 5 }[event.key];
    if (!step) return;
    event.preventDefault();
    lines?.follow();
    seek((shown ?? 0) + step);
  }

  /** Up/Down from nowhere in particular moves into the words. */
  function browse(step: number) {
    const plain = document.querySelector<HTMLElement>('[data-testid="plain-lyrics"]');
    plain?.focus();
    plain?.scrollBy({ top: step * 80 });
    document.querySelector<HTMLElement>('[data-testid="lyric-scroller"] button[tabindex="0"]')?.focus();
  }

  function nudge(ms: number) {
    const uri = sheet.trackUri;
    if (!uri) return;
    const next = ms === 0 ? 0 : offset + ms;
    pending = { uri, ms: next };
    backend
      .setLyricsOffset(uri, next)
      .catch(report)
      .finally(() => {
        if (pending?.uri === uri && pending.ms === next) pending = null;
      });
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey || event.defaultPrevented || app.dialog || app.menu) return;
    const free = event.target === document.body;
    // The sidebar, search box and player bar keep their own keys.
    if (event.key !== 'Escape' && !free && !section.contains(event.target as Node)) return;
    if (event.key === 'Escape') leave();
    // Buttons keep Space for themselves; the seek bar handles its own arrows.
    else if (event.key === ' ' && free) {
      if (!event.repeat) toggle();
    } else if (event.key === 'ArrowLeft') seek((shown ?? 0) - 5);
    else if (event.key === 'ArrowRight') seek((shown ?? 0) + 5);
    else if (free && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) browse(event.key === 'ArrowUp' ? -1 : 1);
    else return;
    event.preventDefault();
  }
</script>

<svelte:window {onkeydown} onpointermove={wake} />

<section bind:this={section} class={['view', { immersive, idle: immersive && idle, clipped: clip, roomy: !panel.open }]} data-testid="view-lyrics" aria-label="Lyrics view">
  <Backdrop cover={track?.coverUrl ?? null} {clip} playing={playback.position.playing} onfail={(url) => (broken = url)} />
  {#if immersive}<div class="drag" data-tauri-drag-region></div>{/if}

  <div class="layout">
    <div class="tools">
      {#if source}
        <p class="credit" data-testid="credit">
          {lyrics.kind === 'synced' ? (lyrics.wordSynced ? 'Word by word' : 'Line by line') : 'Not time-synced'} ·
          {#if site}<Link href={site}>{source}</Link>{:else}{source}{/if}
        </p>
      {/if}
      {#if sheet.romanizable && (lyrics.kind === 'synced' || lyrics.kind === 'plain')}
        <button
          class="chip"
          aria-pressed={romanize}
          onclick={() => backend.updateSettings({ romanize: !romanize }).catch(report)}
          data-testid="romanize">Romanize</button
        >
      {/if}
      {#if lyrics.kind === 'synced'}
        <div class="offset" role="group" aria-label="Lyrics timing">
          <button onclick={() => nudge(-OFFSET_STEP)} aria-label="Show lyrics earlier" title="Show lyrics earlier">−</button>
          <button class="value" onclick={() => nudge(0)} title="Reset timing" data-testid="offset">
            {offset === 0 ? 'Sync' : `${offset > 0 ? '+' : '−'}${(Math.abs(offset) / 1000).toFixed(1)} s`}
          </button>
          <button onclick={() => nudge(OFFSET_STEP)} aria-label="Show lyrics later" title="Show lyrics later">+</button>
        </div>
      {/if}
      {#if available}
        <button class="chip" aria-pressed={screen.canvas} title="The song’s looping video" onclick={toggleCanvas} data-testid="canvas-toggle">Canvas</button>
      {/if}
      <button class="chip full" onclick={immersive ? exitImmersive : enterImmersive} title={immersive ? 'Exit full screen lyrics (Esc)' : 'Full screen lyrics (F)'} data-testid="immersive">
        <Icon name={immersive ? 'collapse' : 'expand'} size={14} />{immersive ? 'Exit full screen' : 'Full screen lyrics'}
      </button>
    </div>

    <header class="now">
      {#key track?.uri}
      {#if !clip}
        {#if track?.coverUrl}<img class="art" src={track.coverUrl} alt="" />{:else}<div class="art"></div>{/if}
      {/if}
      <div class="meta">
        <h1 title={track?.title} data-testid="lyrics-title">{track?.title ?? 'Nothing playing'}</h1>
        <p title={track?.artists.map((a) => a.name).join(', ')}>
          {track ? track.artists.map((a) => a.name).join(', ') : 'Pick a song to see its words'}
        </p>
      </div>
      {/key}
    </header>

    {#if immersive}
      <div class="controls">
      <div class="seek">
        <input
          bind:this={seekBar}
          type="range"
          min="0"
          max={duration}
          step="0.1"
          disabled={!track}
          aria-label="Seek"
          aria-valuetext={time(elapsed)}
          oninput={(e) => {
            scrub ??= shownTrack;
            showTime(Number(e.currentTarget.value));
          }}
          onchange={(e) => commitSeek(Number(e.currentTarget.value))}
          onkeydown={onseekkey}
          onpointerup={releaseSeek}
          onpointercancel={releaseSeek}
          onblur={releaseSeek}
        />
        <div class="times"><span data-testid="lyrics-position">{time(elapsed)}</span><span>{time(duration)}</span></div>
      </div>
      <div class="transport">
        <button class="icon" disabled={!track} onclick={() => backend.previous().catch(report)} aria-label="Previous">
          <svg viewBox="0 0 24 24"><path d="M6 5h2.4v14H6zM20 5.6v12.8a.8.8 0 0 1-1.24.67L9.7 12.67a.8.8 0 0 1 0-1.34l9.06-6.4A.8.8 0 0 1 20 5.6z" /></svg>
        </button>
        <button class="icon play" disabled={!track} onclick={toggle} aria-label={playback.position.playing ? 'Pause' : 'Play'} data-testid="lyrics-play">
          <svg viewBox="0 0 24 24">
            <path d={playback.position.playing ? 'M7 5h3.6v14H7zM13.4 5H17v14h-3.6z' : 'M8 5.3v13.4a.8.8 0 0 0 1.22.68l10.6-6.7a.8.8 0 0 0 0-1.36L9.22 4.62A.8.8 0 0 0 8 5.3z'} />
          </svg>
        </button>
        <button class="icon" disabled={!track} onclick={() => backend.next().catch(report)} aria-label="Next">
          <svg viewBox="0 0 24 24"><path d="M15.600 5H18v14h-2.400zM4 5.600v12.800a.8.8 0 0 0 1.240.67l9.060-6.400a.8.8 0 0 0 0-1.340L5.240 4.930A.8.8 0 0 0 4 5.600z" /></svg>
        </button>
      </div>
    </div>
    {/if}

    <div class="stage">
      {#if lyrics.kind === 'synced'}
        {#key sheet.trackUri}
          <LyricLines bind:this={lines} lines={lyrics.lines} {romanize} onseek={(s) => seek(s + offset / 1000)} />
        {/key}
      {:else if lyrics.kind === 'plain'}
        {#key sheet.trackUri}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <div class="plain" data-testid="plain-lyrics" tabindex="0">
            {romanize && lyrics.romanized ? lyrics.romanized : lyrics.text}
          </div>
        {/key}
      {:else if lyrics.kind === 'loading'}
        <div class="skeleton" role="status" aria-label="Loading lyrics" data-testid="lyrics-loading">
          {#each [72, 54, 84, 46, 66] as width (width)}<span style="width: {width}%"></span>{/each}
        </div>
      {:else}
        <div class="message" data-testid="lyrics-{lyrics.kind}">
          {#if lyrics.kind === 'instrumental'}
            <h2>Instrumental</h2>
            <p>No words in this one. Just listen.</p>
          {:else if lyrics.kind === 'notFound'}
            <h2>No lyrics found</h2>
            <p>None of the lyric sources has this song yet.</p>
            <button class="chip" onclick={() => backend.reloadLyrics().catch(report)}>Search again</button>
          {:else if lyrics.kind === 'error'}
            <h2>Couldn’t load lyrics</h2>
            <p>{lyrics.message}</p>
            <button class="chip" onclick={() => backend.reloadLyrics().catch(report)}>Try again</button>
          {:else}
            <h2>Nothing to sing yet</h2>
            <p>Play a song and its lyrics appear here.</p>
            <button class="chip" onclick={leave}>Browse music</button>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  /* A credit, not a call to action. */
  .credit :global(a) {
    color: inherit;
  }
  .now > :global(*) {
    animation: enter-fade 0.45s var(--ease);
  }
  .view {
    position: relative;
    height: 100%;
    color: #fff;
    overflow: hidden;
    /* Its own stacking context, so the backdrop stays behind only these words. */
    isolation: isolate;
    container-type: size;
  }
  .layout {
    display: grid;
    grid-template:
      'tools' auto
      'stage' minmax(0, 1fr)
      / minmax(0, 1fr);
    height: 100%;
    padding: 0 var(--space-3);
  }
  .drag {
    position: absolute;
    inset: 0 0 auto 0;
    height: var(--titlebar-height);
  }
  .tools {
    /* Above the window's drag strip, which would otherwise take the clicks. */
    position: relative;
    z-index: 1;
    grid-area: tools;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
    min-width: 0;
    padding: var(--space-1) 0 var(--space-2);
  }
  .now {
    grid-area: now;
    display: none;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
  }
  .art {
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--radius-3);
    background: rgb(255 255 255 / 0.08);
    object-fit: cover;
    box-shadow: 0 24px 60px rgb(0 0 0 / 0.45);
  }
  .meta {
    min-width: 0;
    text-shadow: 0 1px 12px rgb(0 0 0 / 0.6);
  }
  h1,
  .meta p {
    margin: 0;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  h1 {
    font-size: clamp(20px, 1.5vw, 28px);
    line-height: 1.3;
    letter-spacing: -0.01em;
  }
  .meta p {
    -webkit-line-clamp: 1;
    line-clamp: 1;
    font-size: var(--text-l);
    line-height: 1.4;
    color: rgb(255 255 255 / 0.62);
  }

  /* In the window, with room: the clip (or the cover, when no panel shows it) on the left. */
  @container (min-width: 760px) {
    .view.clipped:not(.immersive) .layout,
    .view.roomy:not(.immersive) .layout {
      grid-template:
        'tools tools' auto
        'now stage' minmax(0, 1fr)
        / minmax(0, 40cqw) minmax(0, 1fr);
      column-gap: var(--space-4);
    }
    .view.clipped:not(.immersive) .now {
      display: flex;
      align-self: end;
      padding: 0 var(--space-3) var(--space-4);
    }
    .view.roomy:not(.immersive, .clipped) .now {
      display: flex;
      align-self: center;
      justify-self: center;
      width: min(80%, 46cqh);
    }
  }

  /* No room for the source's name beside the buttons. */
  @container (max-width: 519px) {
    .credit {
      display: none;
    }
  }

  /* Full screen: cover, title and transport on one side, the words on the other. */
  .immersive .layout {
    --side: clamp(280px, 34cqw, 560px);
    grid-template:
      'tools tools' auto
      '. stage' minmax(0, 1fr)
      'now stage' auto
      'controls stage' auto
      '. stage' minmax(0, 1fr)
      / var(--side) minmax(0, 1fr);
    column-gap: clamp(var(--space-6), 6cqw, 144px);
    padding: var(--space-3) var(--space-5) 0 var(--space-6);
  }
  .immersive .now {
    display: flex;
    width: min(100%, 48cqh);
    justify-self: center;
  }
  .immersive.clipped .layout {
    grid-template:
      'tools tools' auto
      '. stage' minmax(0, 1fr)
      'now stage' auto
      'controls stage' auto
      / var(--side) minmax(0, 1fr);
    padding-bottom: var(--space-5);
  }
  .tools,
  .controls {
    transition: opacity 0.4s var(--ease);
  }
  .idle {
    cursor: none;
  }
  .idle .tools:not(:focus-within),
  .idle .controls:not(:focus-within) {
    opacity: 0;
  }
  .controls {
    grid-area: controls;
    width: min(100%, 48cqh);
    justify-self: center;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-top: var(--space-3);
  }
  input[type='range'] {
    --fill: 0%;
    -webkit-appearance: none;
    appearance: none;
    display: block;
    width: 100%;
    height: 16px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }
  input[type='range']::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(90deg, #fff var(--fill), rgb(255 255 255 / 0.22) var(--fill));
  }
  input[type='range']::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 12px;
    height: 12px;
    margin-top: -4px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.5);
  }
  .times {
    display: flex;
    justify-content: space-between;
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.55);
  }
  .transport {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: var(--space-4);
  }
  button {
    border: 0;
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  button:disabled,
  input:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border-radius: 50%;
    background: none;
  }
  .icon:not(:disabled):hover {
    background: rgb(255 255 255 / 0.1);
  }
  .icon svg {
    width: 24px;
    height: 24px;
    fill: currentColor;
  }
  .play,
  .play:not(:disabled):hover {
    width: 56px;
    height: 56px;
    background: #fff;
    color: #101117;
  }
  .play:not(:disabled):hover {
    transform: scale(1.04);
  }
  .play svg {
    width: 28px;
    height: 28px;
  }
  .chip,
  .offset {
    height: 32px;
    border-radius: 999px;
    background: rgb(0 0 0 / 0.28);
    font-size: var(--text-s);
    font-weight: 600;
  }
  .chip {
    padding: 0 var(--space-3);
    white-space: nowrap;
  }
  .chip:hover {
    background: rgb(255 255 255 / 0.18);
  }
  .chip[aria-pressed='true'] {
    background: rgb(255 255 255 / 0.22);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.6);
  }
  .full {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .offset {
    display: flex;
    align-items: center;
  }
  .offset button {
    height: 100%;
    min-width: 32px;
    padding: 0;
    background: none;
    border-radius: 999px;
  }
  .offset button:hover {
    background: rgb(255 255 255 / 0.12);
  }
  .offset .value {
    min-width: 64px;
    font-variant-numeric: tabular-nums;
  }
  .credit {
    margin: 0 auto 0 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0 var(--space-3);
    font-size: var(--text-s);
    color: rgb(255 255 255 / 0.62);
  }

  .stage {
    grid-area: stage;
    position: relative;
    min-width: 0;
    min-height: 0;
    container-type: size;
  }
  /* Sized by the column the words are in, not by the window. */
  .stage > :global(*) {
    --lyric-size: clamp(28px, min(6.6cqw, 8cqh), 76px);
    animation: enter-fade 0.45s var(--ease);
  }
  .plain {
    position: absolute;
    inset: 0;
    overflow: auto;
    padding: var(--space-6) var(--space-3);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: calc(var(--lyric-size) * 0.66);
    font-weight: 700;
    line-height: 1.6;
    user-select: text;
    -webkit-user-select: text;
    -webkit-mask-image: linear-gradient(transparent, #000 48px, #000 calc(100% - 48px), transparent);
    mask-image: linear-gradient(transparent, #000 48px, #000 calc(100% - 48px), transparent);
  }
  .message,
  .skeleton {
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: flex-start;
    height: 100%;
    padding: 0 var(--space-3);
  }
  h2 {
    margin: 0;
    font-size: var(--lyric-size);
    line-height: 1.2;
  }
  .message p {
    margin: var(--space-2) 0 var(--space-4);
    font-size: var(--text-l);
    color: rgb(255 255 255 / 0.62);
  }
  .skeleton {
    gap: var(--space-5);
  }
  .skeleton span {
    height: calc(var(--lyric-size) * 0.8);
    border-radius: var(--radius-2);
    background: rgb(255 255 255 / 0.12);
    animation: pulse 1.6s ease-in-out infinite;
  }
  @keyframes pulse {
    50% { opacity: 0.4; }
  }

  /* A narrow full screen (a small window that would not grow): header, words, controls. */
  @container (max-width: 859px) {
    .immersive .layout,
    .immersive.clipped .layout {
      grid-template:
        'tools' auto
        'now' auto
        'stage' minmax(0, 1fr)
        'controls' auto
        / minmax(0, 1fr);
      padding: var(--titlebar-height) var(--space-4) var(--space-3);
    }
    .immersive .now {
      flex-direction: row;
      align-items: center;
      gap: var(--space-3);
      width: auto;
      justify-self: stretch;
    }
    .immersive .art {
      width: 56px;
      border-radius: var(--radius-2);
    }
    .immersive h1,
    .immersive .meta p {
      -webkit-line-clamp: 1;
      line-clamp: 1;
      font-size: var(--text-m);
    }
    .controls {
      flex-direction: row;
      align-items: center;
      gap: var(--space-4);
      width: 100%;
      padding: 0;
    }
    .transport {
      order: -1;
      gap: var(--space-2);
    }
    .seek {
      flex: 1;
    }
  }
</style>
