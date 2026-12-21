<!-- What is playing, transport over the seek bar, and the output controls. -->
<script lang="ts">
  import { app, backend, navigate, positionAt, report } from '../app.svelte';
  import { choosePlaylist, isLiked, muteTarget, nextRepeat, nextShuffle, openMenu, toggleLike, trackMenu, playUris } from '../actions';
  import type { RepeatMode, ShuffleMode } from '../backend/types';
  import { clock } from '../format';
  import { toggleLyrics, togglePlay } from '../shortcuts';
  import Cover from '../ui/Cover.svelte';
  import DeviceList from '../ui/DeviceList.svelte';
  import Icon from '../ui/Icon.svelte';
  import Slider from '../ui/Slider.svelte';
  import { panel, showingQueue, togglePanel, toggleQueue } from './panel.svelte';
  import { screen, toggleFullscreen } from './screen.svelte';

  const playback = $derived(app.snapshot!.playback);
  const track = $derived(playback.track);
  const playing = $derived(playback.position.playing);

  let now = $state(Date.now());
  /** Where a seek was sent, until the engine reports it. */
  let pending = $state<{ at: number; since: typeof playback.position } | null>(null);
  $effect(() => {
    if (!playing) {
      now = Date.now();
      return;
    }
    let frame = requestAnimationFrame(function step() {
      now = Date.now();
      frame = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(frame);
  });
  const position = $derived.by(() => {
    if (pending && pending.since === playback.position) return pending.at;
    const at = positionAt(playback.position, now);
    return track?.durationMs ? Math.min(at, track.durationMs) : at;
  });

  /** The song a drag on the seek bar began on. */
  let scrubbing: string | null = null;
  function seek(ms: number) {
    const from = scrubbing;
    scrubbing = null;
    // The song changed under the drag: the released position is not for this one.
    if (from !== null && from !== track?.uri) return;
    pending = { at: ms, since: playback.position };
    backend.seek(ms).catch(report);
  }

  // Volume follows the drag, without a command per pixel.
  let dragVolume = $state<number | null>(null);
  let sent = 0;
  const volume = $derived(dragVolume ?? playback.volume);
  function slide(value: number) {
    dragVolume = value;
    if (Date.now() - sent < 120) return;
    sent = Date.now();
    backend.setVolume(Math.round(value)).catch(report);
  }
  function setVolume(value: number) {
    dragVolume = value;
    backend.setVolume(Math.round(value)).catch(report).finally(() => (dragVolume = null));
  }
  const mute = () => setVolume(muteTarget(volume));

  const shuffles: Record<ShuffleMode, string> = { off: 'Shuffle off', on: 'Shuffle on', smart: 'Smart shuffle' };
  const repeats: Record<RepeatMode, string> = { off: 'Repeat off', context: 'Repeat all', track: 'Repeat one' };

  let devices = $state(false);
  const elsewhere = $derived(playback.device && !playback.device.isThisDevice ? playback.device.name : null);
</script>

<svelte:window onkeydowncapture={(e) => { if (devices && e.key === 'Escape') { devices = false; e.preventDefault(); } }} />

<footer data-testid="player-bar">
  <div class="now">
    {#if track}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="song" oncontextmenu={(e) => openMenu(e, trackMenu(track, () => void playUris([track.uri])))}>
        <button class="art" aria-label="Open album {track.album.name}" onclick={() => track.album.uri && navigate('album', track.album.uri)}><Cover src={track.coverUrl} /></button>
        {#key track.uri}
        <div class="text">
          <button class="title" data-testid="now-title" title={track.title} onclick={() => track.album.uri && navigate('album', track.album.uri)}>{track.title}</button>
          <span class="artists">
            {#each track.artists as artist, i (i)}{i ? ', ' : ''}<button onclick={() => artist.uri && navigate('artist', artist.uri)}>{artist.name}</button>{/each}
          </span>
        </div>
        {/key}
      </div>
      <button class={['icon', { on: isLiked(track) }]} aria-label={isLiked(track) ? 'Unlike' : 'Like'} aria-pressed={isLiked(track)} title={isLiked(track) ? 'Remove from Liked Songs' : 'Add to Liked Songs'} onclick={() => toggleLike(track)}>
        <Icon name={isLiked(track) ? 'heart-fill' : 'heart'} />
      </button>
      <button class="icon" data-testid="add-to-playlist" aria-label="Add to playlist" aria-haspopup="menu" title="Add to playlist (A)" onclick={(e) => choosePlaylist(track, e.currentTarget)}>
        <Icon name="plus" />
      </button>
    {:else}
      <span class="nothing" data-testid="now-title">Nothing playing</span>
    {/if}
  </div>

  <div class="transport">
    <div class="buttons">
      <button class={['icon', 'mode', { on: playback.shuffle !== 'off' }]} data-testid="shuffle" data-mode={playback.shuffle} aria-label={shuffles[playback.shuffle]} title={shuffles[playback.shuffle]} onclick={() => backend.setShuffle(nextShuffle[playback.shuffle]).catch(report)}>
        <Icon name="shuffle" />
        {#if playback.shuffle === 'smart'}<span class="badge"><Icon name="spark" size={10} /></span>{/if}
      </button>
      <button class="icon" aria-label="Previous" title="Previous (⌘←)" disabled={!track} onclick={() => backend.previous().catch(report)}><Icon name="previous" /></button>
      <button class="main-play" data-testid="play-pause" aria-label={playing ? 'Pause' : 'Play'} title="{playing ? 'Pause' : 'Play'} (Space)" disabled={!track} onclick={togglePlay}>
        <Icon name={playing ? 'pause' : 'play'} size={18} />
      </button>
      <button class="icon" aria-label="Next" title="Next (⌘→)" disabled={!track} onclick={() => backend.next().catch(report)}><Icon name="next" /></button>
      <button class={['icon', 'mode', { on: playback.repeat !== 'off' }]} data-testid="repeat" data-mode={playback.repeat} aria-label={repeats[playback.repeat]} title={repeats[playback.repeat]} onclick={() => backend.setRepeat(nextRepeat[playback.repeat]).catch(report)}>
        <Icon name="repeat" />
        {#if playback.repeat === 'track'}<span class="badge">1</span>{/if}
      </button>
    </div>
    <div class="seek">
      <span data-testid="position">{clock(position)}</span>
      <Slider label="Seek" value={position} max={track?.durationMs ?? 0} step={5000} disabled={!track?.durationMs} preview={clock} input={() => (scrubbing ??= track?.uri ?? null)} commit={seek} cancel={() => (scrubbing = null)} />
      <span data-testid="length">{clock(track?.durationMs ?? 0)}</span>
    </div>
  </div>

  <div class="output">
    {#if elsewhere}<span class="elsewhere" title="Playing on {elsewhere}">{elsewhere}</span>{/if}
    <button class={['icon', { on: app.route.view === 'lyrics' }]} aria-label="Lyrics" aria-pressed={app.route.view === 'lyrics'} title="Lyrics (⌘L)" onclick={toggleLyrics}><Icon name="lyrics" /></button>
    <button class={['icon', { on: showingQueue() }]} aria-label="Queue" aria-pressed={showingQueue()} title="Queue" onclick={toggleQueue}><Icon name="queue" /></button>
    <button class={['icon', 'panel-toggle', { on: panel.open && !showingQueue() }]} aria-label="Now playing panel" aria-pressed={panel.open && !showingQueue()} title="Now playing panel" onclick={togglePanel}><Icon name="panel" /></button>
    <button class={['icon', { on: devices || !!elsewhere }]} aria-label="Devices" aria-expanded={devices} title="Devices" onclick={() => (devices = !devices)}><Icon name="devices" /></button>
    <button class="icon" aria-label={volume > 0 ? 'Mute' : 'Unmute'} title={volume > 0 ? 'Mute' : 'Unmute'} onclick={mute}>
      <Icon name={volume === 0 ? 'mute' : volume < 50 ? 'quiet' : 'volume'} />
    </button>
    <div class="volume">
      <Slider label="Volume" value={volume} max={100} step={5} preview={(v) => `${Math.round(v)}%`} input={slide} commit={setVolume} cancel={() => (dragVolume = null)} />
    </div>
    <button class="icon" data-testid="fullscreen" aria-label={screen.full ? 'Exit full screen' : 'Full screen window'} aria-pressed={screen.full} title="{screen.full ? 'Exit full screen' : 'Full screen window'} (⇧F)" onclick={toggleFullscreen}><Icon name={screen.full ? 'collapse' : 'expand'} /></button>
  </div>

  {#if devices}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="scrim" onpointerdown={() => (devices = false)}></div>
    <div class="popover" role="dialog" aria-label="Devices" data-testid="device-picker">
      <h3>Play on</h3>
      <DeviceList chosen={() => (devices = false)} />
    </div>
  {/if}
</footer>

<style>
  .text {
    animation: enter-rise var(--medium) var(--ease);
  }
  footer {
    grid-area: bar;
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) minmax(0, 1fr);
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    background: var(--surface);
    border-top: 1px solid var(--border);
  }
  .now,
  .song {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }
  .now {
    gap: var(--space-2);
  }
  .art {
    width: 56px;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: var(--radius-1);
    background: none;
  }
  .text {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
  }
  .title,
  .artists button {
    padding: 0;
    border: 0;
    background: none;
  }
  .title,
  .artists {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .title {
    font-weight: 600;
  }
  .artists {
    color: var(--text-dim);
    font-size: var(--text-s);
  }
  .title:hover,
  .artists button:hover {
    text-decoration: underline;
  }
  .artists button {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    vertical-align: bottom;
  }
  .nothing {
    color: var(--text-faint);
  }
  .transport {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .main-play {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--text);
    color: var(--bg);
  }
  .main-play:hover:not(:disabled) {
    transform: scale(1.06);
  }
  .mode {
    position: relative;
  }
  .mode.on::after {
    content: '';
    position: absolute;
    bottom: 1px;
    left: 50%;
    width: 4px;
    height: 4px;
    margin-left: -2px;
    border-radius: 50%;
    background: var(--accent);
  }
  .badge {
    position: absolute;
    top: 1px;
    right: 0;
    font-size: 10px;
    font-weight: 800;
    line-height: 1;
  }
  .seek {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    max-width: 640px;
    color: var(--text-dim);
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
  }
  .seek span {
    width: 40px;
    flex: none;
    text-align: center;
  }
  .output {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    min-width: 0;
  }
  .volume {
    display: flex;
    width: 96px;
    flex: none;
    margin-left: var(--space-1);
  }
  .elsewhere {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--accent);
    font-size: var(--text-s);
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 10;
  }
  .popover {
    transform-origin: bottom right;
    animation: enter-pop 160ms var(--ease);
    position: absolute;
    right: var(--space-3);
    bottom: calc(100% + var(--space-2));
    z-index: 11;
    width: 320px;
    padding: var(--space-2);
    background: var(--surface-raised);
    border: 1px solid var(--border);
    border-radius: var(--radius-2);
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.55);
  }
  h3 {
    margin: var(--space-2) var(--space-3);
    font-size: var(--text-m);
  }
  @media (max-width: 1099px) {
    .panel-toggle {
      display: none;
    }
    .volume {
      width: 72px;
    }
  }
  @media (max-width: 999px) {
    footer {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) auto;
      gap: var(--space-2);
    }
    .buttons {
      gap: var(--space-2);
    }
    .volume {
      width: 56px;
    }
    .elsewhere {
      display: none;
    }
  }
</style>
