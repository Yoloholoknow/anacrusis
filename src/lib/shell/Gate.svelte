<!-- Shown until there is an account: sign in, or first-time setup help. -->
<script lang="ts">
  import { app, backend, report } from '../app.svelte';
  import Icon from '../ui/Icon.svelte';
  import KeyField from '../ui/KeyField.svelte';
  import Link from '../ui/Link.svelte';

  const auth = $derived(app.snapshot!.auth);
  const signingIn = $derived(auth.state === 'signingIn');

  const signIn = () => backend.signIn().catch(report);
  let changing = $state(false);
  const redirect = 'http://127.0.0.1:8888/callback';
  let copied = $state(false);
  const copy = () => navigator.clipboard.writeText(redirect).then(() => (copied = true), report);
  const saveClientId = async (id: string) => {
    app.snapshot!.auth = await backend.setClientId(id);
    changing = false;
  };
</script>

{#snippet clientId()}
  <KeyField label="Client ID" hint="32 letters and numbers." value={app.snapshot!.settings.clientId ?? ''} save={saveClientId} />
{/snippet}

<main class="gate" data-testid="gate">
  <div class="card">
    <span class="mark"><Icon name="disc" size={40} /></span>
    {#if !auth.hasClientId}
      <h1>One thing to set up</h1>
      <p>Anacrusis needs the client ID of your own free Spotify developer app.</p>
      <ol>
        <li>Create an app at <Link href="https://developer.spotify.com/dashboard">developer.spotify.com/dashboard</Link>.</li>
        <li>Give it this redirect URI:
          <span class="uri"><code class="path">{redirect}</code>
            <button class="text-button" aria-label="Copy redirect URI" onclick={copy}>{copied ? 'Copied' : 'Copy'}</button></span></li>
        <li>Copy its Client ID (not the secret) and paste it here.</li>
      </ol>
      <div class="entry">{@render clientId()}</div>
    {:else}
      <h1>Welcome to Anacrusis</h1>
      <p>Sign in with your Spotify Premium account to play your library.</p>
      <button class="pill primary" disabled={signingIn} onclick={signIn}>{signingIn ? 'Waiting for your browser…' : 'Sign in with Spotify'}</button>
      {#if signingIn}<p class="small">Approve the request in the browser window that opened.</p>{/if}
      <button class="text-button small" aria-expanded={changing} onclick={() => (changing = !changing)}>Use a different client ID</button>
      {#if changing}<div class="entry">{@render clientId()}</div>{/if}
    {/if}
    {#if auth.message}<p class="message" role="status">{auth.message}</p>{/if}
  </div>
</main>

<style>
  .uri {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .gate {
    display: grid;
    place-items: center;
    height: 100%;
    overflow: auto;
    padding: var(--space-6);
    background: radial-gradient(900px 600px at 50% 0%, rgb(139 156 255 / 0.22), transparent 70%);
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 480px;
    max-width: 100%;
    text-align: center;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 80px;
    height: 80px;
    border-radius: var(--radius-3);
    background: linear-gradient(140deg, #8b9cff, #4b3fa8);
    color: #fff;
  }
  h1 {
    margin: var(--space-4) 0 var(--space-2);
    font-size: var(--text-xl);
  }
  p {
    margin: 0 0 var(--space-4);
    color: var(--text-dim);
  }
  ol {
    margin: 0 0 var(--space-2);
    text-align: left;
    color: var(--text-dim);
  }
  .path {
    user-select: text;
    -webkit-user-select: text;
    overflow-wrap: anywhere;
  }
  .entry {
    align-self: stretch;
    margin-top: var(--space-3);
  }
  .small {
    margin-top: var(--space-3);
    font-size: var(--text-s);
  }
  .message {
    margin-top: var(--space-3);
    color: var(--text);
  }
</style>
