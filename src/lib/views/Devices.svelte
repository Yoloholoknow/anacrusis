<!-- Where the music is, and where else it can go. -->
<script lang="ts">
  import { app, backend, report } from '../app.svelte';
  import { names } from '../format';
  import Cover from '../ui/Cover.svelte';
  import DeviceList from '../ui/DeviceList.svelte';
  import Icon from '../ui/Icon.svelte';
  import Slider from '../ui/Slider.svelte';

  const playback = $derived(app.snapshot!.playback);
  const setVolume = (value: number) => backend.setVolume(Math.round(value)).catch(report);
</script>

<div class="page-title">
  <h1>Devices</h1>
  <span>Choose where the music plays</span>
</div>

{#if playback.track}
  <section class="now">
    <span class="art"><Cover src={playback.track.coverUrl} /></span>
    <div>
      <small>{playback.position.playing ? 'Playing' : 'Paused'} on {playback.device?.name ?? 'Anacrusis'}</small>
      <strong>{playback.track.title}</strong>
      <span>{names(playback.track.artists)}</span>
      <div class="volume">
        <Icon name="volume" />
        <Slider label="Device volume" value={playback.volume} max={100} step={5} preview={(v) => `${Math.round(v)}%`} commit={setVolume} />
        <span>{playback.volume}%</span>
      </div>
    </div>
  </section>
{/if}

<h2>Available devices</h2>
<DeviceList large />

<h2>Don’t see your device?</h2>
<div class="tips">
  <p><Icon name="speaker" size={20} />Open Spotify on it, signed in to the same account.</p>
  <p><Icon name="devices" size={20} />Put it on the same Wi-Fi network as this Mac.</p>
  <p><Icon name="smartphone" size={20} />From your phone, pick “Anacrusis” to control this app.</p>
</div>

<style>
  .now {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-4);
    border-radius: var(--radius-3);
    background: linear-gradient(120deg, var(--accent-soft), var(--surface) 60%);
  }
  .art {
    width: 144px;
    flex: none;
  }
  .art :global(.cover) {
    border-radius: var(--radius-2);
  }
  .now > div {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  small {
    color: var(--accent);
    font-weight: 600;
  }
  strong {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: var(--text-xl);
    line-height: 1.25;
  }
  .now > div > span {
    color: var(--text-dim);
  }
  .volume {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    max-width: 360px;
    margin-top: var(--space-3);
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .tips {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--space-3);
  }
  .tips p {
    display: flex;
    gap: var(--space-3);
    margin: 0;
    padding: var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-2);
    color: var(--text-dim);
  }
</style>
