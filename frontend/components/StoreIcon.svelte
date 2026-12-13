<script lang="ts" module>
  import battleNet from '../../assets/stores/battledotnet.svg';
  import ea from '../../assets/stores/ea.svg';
  import epic from '../../assets/stores/epicgames.svg';
  import gog from '../../assets/stores/gogdotcom.svg';
  import steam from '../../assets/stores/steam.svg';
  import ubisoft from '../../assets/stores/ubisoft.svg';
  import xbox from '../../assets/stores/xbox.svg';

  const logos = {
    'Battle.net': battleNet,
    EA: ea,
    Epic: epic,
    GOG: gog,
    Steam: steam,
    'Ubisoft Connect': ubisoft,
    Xbox: xbox,
    'Game Pass': xbox,
  };
</script>

<script lang="ts">
  import Icon from './Icon.svelte';
  let { store }: { store: keyof typeof logos | 'PC' | 'Physical' } = $props();
</script>

<span class="store-icon" data-store={store} aria-hidden="true">
  {#if store === 'PC' || store === 'Physical'}
    <Icon name={store === 'PC' ? 'monitor' : 'disc'} />
  {:else}
    <span class="logo" style:mask-image={`url("${logos[store]}")`}></span>
  {/if}
</span>

<style>
  .store-icon {
    display: grid;
    flex: none;
    width: 1em;
    height: 1em;
    font-size: 18px;
  }
  .logo,
  .store-icon :global(svg) {
    width: 100%;
    height: 100%;
  }
  .logo {
    background: currentColor;
    mask: center / contain no-repeat;
  }
</style>
