<script lang="ts">
  import { untrack } from 'svelte';
  import { coverThumbnail } from '../lib/artwork';
  import type { Game } from '../lib/model';
  let { game, kind }: { game: Game; kind: 'background' | 'logo' } = $props();
  let url = $state<string | null>(null);
  let failed = $state(false);
  let loaded = $state(false);
  // Demo entries hotlink public store artwork; real libraries resolve local
  // art through the desktop thumbnail queue.
  const path = $derived(game.metadata[kind]);
  const remote = $derived(
    path?.startsWith('http://') || path?.startsWith('https://') ? path : null,
  );
  $effect(() => {
    path;
    url = null;
    loaded = false;
    failed = false;
    if (remote) return;
    let alive = true;
    coverThumbnail(
      untrack(() => $state.snapshot(game)),
      kind,
    ).then((value) => {
      if (alive) url = value;
    });
    return () => {
      alive = false;
    };
  });
</script>

{#if !failed}
  {#if url}<img
      src={url}
      alt=""
      decoding="async"
      class:cover-ready={loaded}
      onload={() => (loaded = true)}
      onerror={() => (failed = true)}
    />{:else if remote}<img
      src={remote}
      alt=""
      decoding="async"
      class:cover-ready={loaded}
      onload={() => (loaded = true)}
      onerror={() => (failed = true)}
    />{/if}
{/if}
