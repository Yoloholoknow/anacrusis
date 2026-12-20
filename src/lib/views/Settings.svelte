<script lang="ts">
  import { app, backend, report } from '../app.svelte';
  import type { BackupStatus } from '../backend/types';
  import KeyField from '../ui/KeyField.svelte';
  import Link from '../ui/Link.svelte';

  const auth = $derived(app.snapshot!.auth);
  const settings = $derived(app.snapshot!.settings);
  const shortcuts: [string, [string, string][]][] = [
    ['Playback', [
      ['Play or pause', 'Space'], ['Next / previous song', 'N / P or ⌘→ / ⌘←'],
      ['Volume up / down', '+ / − or ⌘↑ / ⌘↓'], ['Mute', 'M'], ['Shuffle / repeat', 'S / R'],
    ]],
    ['Go to', [
      ['Search', '/ or ⌘K or ⌘F'], ['Settings', '⌘,'], ['Queue / now playing panel', 'Q / \\'],
      ['Album / artist of this song', 'V / ⇧V'], ['Back / forward', '⌘[ / ⌘]'],
      ['Close or go back', 'Esc'], ['This list', '?'],
    ]],
    ['Lyrics', [['Show lyrics', '⌘L'], ['Romanize', 'T'], ['Full screen lyrics', 'F']]],
    ['Song lists', [
      ['Play selected song', 'Enter'], ['Song actions', 'Right-click or ⇧F10'],
      ['Reorder in your playlist', 'Drag or ⌥↑ / ⌥↓'],
    ]],
  ];
  let keyboard = $state<HTMLElement>();
  $effect(() => {
    if (!app.keysFocus || !keyboard) return;
    app.keysFocus = 0;
    const section = keyboard;
    // After the window has restored this view's own scroll position.
    requestAnimationFrame(() => section.scrollIntoView());
  });
  const romanize = () => backend.updateSettings({ romanize: !settings.romanize }).catch(report);
  const levelling = () => backend.updateSettings({ levelling: !settings.levelling }).catch(report);

  let backup = $state<BackupStatus | null>(null);
  let key = $state('');
  let busy = $state('');
  const run = async (what: string, call: () => Promise<BackupStatus>) => {
    busy = what;
    try {
      backup = await call();
      if (what === 'key') key = '';
    } catch (error) {
      report(error);
    } finally {
      busy = '';
    }
  };
  void run('', () => backend.getBackup());
  const saveKey = (event: SubmitEvent) => {
    event.preventDefault();
    void run('key', () => backend.setBackupKey(key));
  };
</script>

{#snippet clientHint()}
  From your app on <Link href="https://developer.spotify.com/dashboard">developer.spotify.com/dashboard</Link>. Changing it signs you out.
{/snippet}
{#snippet spicyHint()}
  Optional. Adds more word-by-word lyrics from <Link href="https://spicylyrics.org">Spicy Lyrics</Link>.
{/snippet}

<div class="page-title"><h1>Settings</h1></div>
<div class="columns">
  <div>
    <section>
      <h2>Account</h2>
      <p>Signed in as <strong>{auth.userName ?? 'Spotify user'}</strong></p>
      <button class="pill" onclick={() => backend.signOut().catch(report)}>Sign out</button>
      <div class="apart">
        <KeyField label="Spotify client ID" hint={clientHint}
          value={settings.clientId ?? ''} save={(id) => backend.setClientId(id)} />
      </div>
    </section>
    <section>
      <h2>Playback</h2>
      <label class="switch">
        <span><strong>Volume levelling</strong><small>Turns loud songs down so they match quiet ones.</small></span>
        <input type="checkbox" role="switch" checked={settings.levelling} onchange={levelling} />
      </label>
      <p class="note">Streams at 320 kbps, the highest Anacrusis can play.</p>
    </section>
    <section>
      <h2>Lyrics</h2>
      <label class="switch">
        <span><strong>Romanize lyrics</strong><small>Show Japanese, Chinese and Korean lines in Latin letters.</small></span>
        <input type="checkbox" role="switch" checked={settings.romanize} onchange={romanize} />
      </label>
      <div class="apart">
        <KeyField label="Spicy Lyrics key" hint={spicyHint} secret saved={settings.hasSpicyKey}
          save={(key) => backend.setSpicyKey(key)} remove={() => backend.setSpicyKey('')} />
      </div>
    </section>
    {#if backup}
      <section data-testid="backup">
        <h2>Backup player</h2>
        <p>If Spotify refuses Anacrusis a song's audio, playback moves to Spotify's own background player, Soloist. It needs Premium and your API key from <Link href="https://developer.spotify.com/dashboard/soloist">Spotify for Developers</Link>, and shows as <strong>Anacrusis Player</strong>.</p>
        <ol class="steps">
          <li class={{ done: backup.installed }}>
            <span><strong>Download from Spotify</strong><small>About 11 MB. Anacrusis checks Spotify's signature before using it.</small></span>
            <button class="pill" disabled={busy !== ''} onclick={() => run('install', () => backend.installBackup())}>
              {busy === 'install' ? 'Downloading…' : backup.installed ? 'Update' : 'Download'}
            </button>
          </li>
          <li class={{ done: backup.hasKey }}>
            <span><strong>API key</strong><small>Stored by Soloist in a folder only you can read.</small></span>
            <form onsubmit={saveKey}>
              <input type="password" aria-label="Soloist API key" placeholder={backup.hasKey ? 'Saved' : 'Paste key'}
                autocomplete="off" spellcheck="false" bind:value={key} disabled={!backup.installed} />
              <button class="pill" disabled={!backup.installed || !key.trim() || busy !== ''}>Save</button>
            </form>
          </li>
          <li class={{ done: backup.running }}>
            <span><strong>Pair once</strong><small>Start it, then pick Anacrusis Player in the device list of a Spotify app on this network.</small></span>
            <button class="pill" disabled={!backup.installed || !backup.hasKey || backup.running || busy !== ''}
              onclick={() => run('start', () => backend.startBackup())}>
              {backup.running ? 'Running' : 'Start'}
            </button>
          </li>
        </ol>
        {#if backup.message}<p class="problem" role="status">{backup.message}</p>{/if}
        {#if backup.installed || backup.hasKey}
          <button class="link" disabled={busy !== ''} onclick={() => run('remove', () => backend.removeBackup())}>Remove backup player</button>
        {/if}
      </section>
    {/if}
    <section>
      <h2>Configuration</h2>
      <p>The client ID and lyrics key are saved in this file, readable only by you.</p>
      <code>{auth.configPath}</code>
      <p><button class="pill" onclick={() => backend.showConfig().catch(report)}>Show in Finder</button></p>
    </section>
  </div>
  <section>
    <h2 bind:this={keyboard}>Keyboard</h2>
    {#each shortcuts as [group, rows] (group)}
      <h3>{group}</h3>
      <dl>
        {#each rows as [what, keys] (what)}<div><dt>{what}</dt><dd>{keys}</dd></div>{/each}
      </dl>
    {/each}
  </section>
</div>

<style>
  .columns {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: start;
    gap: var(--space-3);
  }
  .columns > div {
    display: grid;
    gap: var(--space-3);
  }
  section {
    padding: var(--space-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-3);
    background: var(--surface);
  }
  h2 {
    margin-top: 0;
  }
  /* Clear of the top bar when ? scrolls here. */
  h2 {
    scroll-margin-top: 80px;
  }
  .apart {
    margin-top: var(--space-4);
    padding-top: var(--space-4);
    border-top: 1px solid var(--border);
  }
  .note {
    margin-bottom: 0;
    font-size: var(--text-s);
  }
  p {
    color: var(--text-dim);
  }
  p strong {
    color: var(--text);
  }
  code {
    user-select: text;
    -webkit-user-select: text;
    overflow-wrap: anywhere;
  }
  .steps {
    display: grid;
    gap: var(--space-3);
    margin: 0 0 var(--space-3);
    padding: 0;
    counter-reset: step;
    list-style: none;
  }
  /* Number, then the words with their control underneath, at every width. */
  li {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr);
    gap: var(--space-2) var(--space-3);
    align-items: start;
    counter-increment: step;
  }
  li > button,
  li > form {
    grid-column: 2;
    justify-self: start;
  }
  li::before {
    content: counter(step);
    display: grid;
    grid-row: 1;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--selected);
    font-variant-numeric: tabular-nums;
    transition: background-color var(--fast), color var(--fast);
  }
  li.done::before {
    content: '✓';
    background: var(--accent);
    color: var(--bg);
  }
  li > span {
    display: flex;
    grid-column: 2;
    flex-direction: column;
  }
  form {
    display: flex;
    gap: var(--space-2);
  }
  form input {
    width: 180px;
    height: 32px;
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .problem {
    color: var(--danger);
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-dim);
    text-decoration: underline;
    cursor: pointer;
  }
  .switch {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }
  .switch span {
    display: flex;
    flex-direction: column;
  }
  small {
    color: var(--text-dim);
  }
  /* A macOS-style switch, not the bare checkbox. */
  input[type='checkbox'] {
    -webkit-appearance: none;
    appearance: none;
    position: relative;
    flex: none;
    width: 40px;
    height: 24px;
    margin: 0;
    border-radius: 999px;
    background: var(--selected);
    cursor: pointer;
    transition: background-color var(--fast);
  }
  input[type='checkbox']::after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--text);
    transition: translate var(--fast) var(--ease);
  }
  input[type='checkbox']:checked {
    background: var(--accent);
  }
  input[type='checkbox']:checked::after {
    translate: 16px 0;
  }
  h3 {
    margin: var(--space-4) 0 0;
    font-size: var(--text-s);
    color: var(--text);
  }
  h2 + h3 {
    margin-top: 0;
  }
  dl {
    margin: 0;
  }
  dl div {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) 0;
    border-bottom: 1px solid var(--border);
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
    text-align: right;
  }
  @container (max-width: 640px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
