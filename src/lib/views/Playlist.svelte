<!-- One playlist, or every playlist when no uri is given. -->
<script lang="ts">
  import { app, loadPlaylists, navigate } from '../app.svelte';
  import { createPlaylist, playContext, playlistMenu } from '../actions';
  import type { Playlist } from '../backend/types';
  import { count } from '../format';
  import Grid from '../ui/Grid.svelte';
  import MediaCard from '../ui/MediaCard.svelte';
  import Skeleton from '../ui/Skeleton.svelte';
  import Status from '../ui/Status.svelte';
  import PlaylistPage from './PlaylistPage.svelte';

  const uri = app.route.uri;
</script>

{#snippet card(p: Playlist)}
  <MediaCard title={p.name} sub="{count(p.trackCount, 'song')} · {p.owner}" cover={p.coverUrl} icon="list"
    current={app.snapshot!.playback.contextUri === p.uri}
    open={() => navigate('playlist', p.uri)} play={() => playContext(p.uri)} menu={() => playlistMenu(p)} />
{/snippet}

{#if uri}
  <PlaylistPage {uri} />
{:else}
  <div class="page-title">
    <h1>Playlists</h1>
    <button class="pill" onclick={() => createPlaylist()}>New playlist</button>
  </div>
  {#if app.playlists === null}
    <Skeleton kind="cards" />
  {:else if app.playlistsError && !app.playlists.length}
    <Status error={app.playlistsError} retry={loadPlaylists} />
  {:else if !app.playlists.length}
    <Status icon="list" title="No playlists yet" body="Make one, then add songs from the right-click menu." />
  {:else}
    <Grid items={app.playlists} {card} />
  {/if}
{/if}
