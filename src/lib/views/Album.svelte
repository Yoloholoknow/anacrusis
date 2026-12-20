<!-- One album, or the saved albums when no uri is given. -->
<script lang="ts">
  import { app } from '../app.svelte';
  import AlbumPage from './AlbumPage.svelte';
  import SavedAlbums from './SavedAlbums.svelte';

  const uri = app.route.uri;
</script>

{#if uri}<AlbumPage {uri} />{:else}<SavedAlbums />{/if}
