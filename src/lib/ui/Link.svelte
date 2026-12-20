<!-- A web page, opened in the default browser: the web view does not follow links. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { backend, report } from '../app.svelte';

  let { href, children }: { href: string; children: Snippet } = $props();

  function onclick(event: MouseEvent) {
    event.preventDefault();
    backend.openLink(href).catch(report);
  }
</script>

<a {href} {onclick} onauxclick={(event) => event.preventDefault()}>{@render children()}</a>

<style>
  a {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  a:hover {
    color: var(--text);
  }
</style>
