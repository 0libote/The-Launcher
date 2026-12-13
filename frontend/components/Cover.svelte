<script lang="ts">
  import { desktop } from '../lib/api';
  import { coverThumbnail } from '../lib/artwork';
  import { source, type Game } from '../lib/model';
  import StoreIcon from './StoreIcon.svelte';
  let { game, url = null }: { game: Game; url?: string | null } = $props();
  let failed = $state(false);
  let loaded = $state(false);
  let element = $state<HTMLDivElement>();
  let localUrl = $state<string | null>(null);
  // Demo entries hotlink public store artwork; real libraries resolve local
  // art through the desktop thumbnail queue below.
  const remote = $derived(
    game.cover?.startsWith('http://') || game.cover?.startsWith('https://')
      ? game.cover
      : null,
  );
  const path = $derived(
    game.cover ?? (!game.metadata.generated_cover && game.metadata.store_cover),
  );
  $effect(() => {
    const node = element;
    localUrl = null;
    if (!node || !path || !desktop || url) return;
    let alive = true;
    let loaded = false;
    // Keep resolved images mounted to avoid flashing on scroll.
    const observer = new IntersectionObserver(
      (entries) => {
        if (loaded || !entries.some((entry) => entry.isIntersecting)) return;
        loaded = true;
        coverThumbnail($state.snapshot(game)).then((value) => {
          if (alive) {
            localUrl = value;
            failed = !value;
          }
        });
        observer.disconnect();
      },
      { rootMargin: '200px' },
    );
    observer.observe(node);
    return () => {
      alive = false;
      observer.disconnect();
    };
  });
  $effect(() => {
    url;
    path;
    failed = false;
    loaded = false;
  });
  const waiting = $derived(
    desktop && !failed && !url && !localUrl && !remote && !!path,
  );
</script>

<div aria-hidden="true" bind:this={element} class="cover">
  {#if (url || localUrl || remote) && !failed}<img
      src={url || localUrl || remote || ''}
      alt=""
      loading="lazy"
      decoding="async"
      class:cover-ready={loaded}
      onload={() => (loaded = true)}
      onerror={() => (failed = true)}
    />
  {:else if waiting}<div class="cover-loading" aria-hidden="true"></div>
  {:else}<StoreIcon store={source(game)} />{/if}
</div>
