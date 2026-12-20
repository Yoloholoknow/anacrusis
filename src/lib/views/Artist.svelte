<!-- One artist, or the followed artists when no uri is given. -->
<script lang="ts">
  import { app } from '../app.svelte';
  import ArtistPage from './ArtistPage.svelte';
  import FollowedArtists from './FollowedArtists.svelte';

  const uri = app.route.uri;
</script>

{#if uri}<ArtistPage {uri} />{:else}<FollowedArtists />{/if}
