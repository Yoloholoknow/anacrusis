<!-- Connect devices; choosing one moves playback there. -->
<script lang="ts">
  import { app, backend, report, toast } from '../app.svelte';
  import type { Device } from '../backend/types';
  import { resource } from '../resource.svelte';
  import Icon from './Icon.svelte';
  import Skeleton from './Skeleton.svelte';
  import Status from './Status.svelte';

  let { large = false, chosen }: { large?: boolean; chosen?: () => void } = $props();

  // Written only by a fresh answer: a cached list must not overwrite a newer event.
  const loaded = resource(() => 'devices', async () => (app.devices = await backend.getDevices()));
  const devices = $derived(app.devices.length ? app.devices : (loaded.data ?? []));

  const describe = (d: Device) =>
    d.isActive ? 'Playing here' : d.isThisDevice ? 'This app' : d.kind.charAt(0).toUpperCase() + d.kind.slice(1);
  const icon = (kind: string) => (['computer', 'speaker', 'smartphone', 'tv'].includes(kind) ? kind : 'speaker');

  async function choose(device: Device) {
    if (device.isActive) return;
    try {
      await backend.transferPlayback(device.id);
      toast(`Playing on ${device.name}`);
      chosen?.();
    } catch (error) {
      report(error);
    }
  }
</script>

{#if loaded.error && !devices.length}
  <Status compact error={loaded.error} retry={loaded.retry} />
{:else if !loaded.data && !devices.length}
  <Skeleton n={3} />
{:else}
  <ul class={{ large }} data-testid="devices">
    {#each devices as device (device.id)}
      <li>
        <button class={{ active: device.isActive }} aria-current={device.isActive} onclick={() => choose(device)}>
          <Icon name={icon(device.kind)} size={large ? 32 : 20} />
          <span><strong>{device.name}</strong><small>{describe(device)}</small></span>
          {#if device.isActive}<Icon name="volume" size={18} />{/if}
        </button>
      </li>
    {:else}
      <li class="none">No devices found. Open Spotify on another device to see it here.</li>
    {/each}
  </ul>
  <button class="text-button" onclick={loaded.retry}>Refresh devices</button>
{/if}

<style>
  ul {
    display: grid;
    gap: var(--space-1);
    margin: 0 0 var(--space-2);
    padding: 0;
    list-style: none;
  }
  .large {
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: var(--space-3);
  }
  button:not(.text-button) {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: 1px solid transparent;
    border-radius: var(--radius-2);
    background: none;
    text-align: left;
  }
  .large button:not(.text-button) {
    min-height: 96px;
    background: var(--surface);
    border-color: var(--border);
  }
  button:not(.text-button):hover {
    background: var(--hover);
  }
  button.active {
    color: var(--accent);
    border-color: var(--accent) !important;
  }
  span {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  strong {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-weight: 600;
  }
  small {
    color: var(--text-dim);
  }
  /* Lined up with the device names above it. */
  .text-button {
    padding: var(--space-1) var(--space-3);
  }
  .none {
    padding: var(--space-3);
    color: var(--text-dim);
  }
</style>
