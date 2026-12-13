<script lang="ts">
  import { identity, source, type Game } from '../lib/model';
  import ArtworkImage from './ArtworkImage.svelte';
  import Cover from './Cover.svelte';
  import StoreIcon from './StoreIcon.svelte';

  let {
    game,
    url = null,
    display = false,
  }: {
    game: Game;
    url?: string | null;
    display?: boolean;
  } = $props();

  const platform = $derived(
    game.target.kind === 'physical' ? game.target.platform : source(game),
  );
  const format = $derived(
    game.target.kind === 'physical' ? game.target.format : 'Disc',
  );
  const disc = $derived(
    /disc|disk|dvd|blu[- ]?ray|\bcd\b/i.test(format) && !/floppy/i.test(format),
  );
  let platter = $state<HTMLDivElement>();
  let glint = $state<HTMLDivElement>();

  export function spin(launched: Game) {
    if (
      !platter ||
      !glint ||
      identity(game) !== identity(launched) ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    )
      return;
    for (const motion of platter.getAnimations({ subtree: true })) {
      if (motion.id === 'disc-launch') motion.cancel();
    }
    const timing = { id: 'disc-launch', duration: 1050 };
    const out = 'translate(var(--eject, 16%), -4%)';
    platter.animate(
      [
        {
          transform: 'translate(0, 0) rotate(5deg)',
          easing: 'cubic-bezier(.2,.65,.35,1)',
        },
        {
          transform: out + ' rotate(28deg)',
          offset: 0.26,
          easing: 'cubic-bezier(.36,0,.3,1)',
        },
        {
          transform: out + ' rotate(365deg)',
          offset: 0.79,
          easing: 'ease-in-out',
        },
        { transform: 'translate(0, 0) rotate(365deg)' },
      ],
      timing,
    );
    glint.animate(
      [
        { opacity: 0, transform: 'translateX(-100%)' },
        { opacity: 0.9, offset: 0.48 },
        { opacity: 0, transform: 'translateX(100%)', offset: 0.81 },
        { opacity: 0 },
      ],
      timing,
    );
  }
</script>

<div class="package" class:display aria-hidden="true" data-platform={platform}>
  {#if display && disc}
    <div class="disc" bind:this={platter}>
      <div class="label">
        {#if game.metadata.background}
          <ArtworkImage {game} kind="background" />
        {:else}
          <Cover {game} {url} />
        {/if}
      </div>
      <div class="hub"></div>
      <div class="glint" bind:this={glint}></div>
    </div>
  {:else if display && /cartridge|game card/i.test(format)}
    <div class="cartridge"><Cover {game} {url} /></div>
  {/if}
  <div class="box">
    <div class="strip">
      <StoreIcon store={source(game)} />
      <span>{(platform === 'PC' ? 'PC Game' : platform).toUpperCase()}</span>
    </div>
    <Cover {game} {url} />
  </div>
</div>

<style>
  .package {
    --plastic: #263341;
    --strip: #1e2935;
    position: relative;
    isolation: isolate;
    width: 100%;
    aspect-ratio: 2/3;
    container-type: inline-size;
    border-radius: 5px;
  }
  [data-platform^='Xbox' i],
  [data-platform='Game Pass'] {
    --plastic: #6eb829;
    --strip: #10722d;
  }
  [data-platform='Steam'] {
    --plastic: #447ba4;
    --strip: #153456;
  }
  [data-platform='Epic'] {
    --plastic: #444854;
    --strip: #191a1e;
  }
  [data-platform='GOG'] {
    --plastic: #8754a8;
    --strip: #563273;
  }
  [data-platform^='PlayStation' i] {
    --plastic: #1b7bec;
    --strip: #12499c;
  }
  [data-platform^='Nintendo' i] {
    --plastic: #eb4344;
    --strip: #b20b16;
  }
  .box {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    padding: 1.8cqw 2cqw 2.6cqw 4.2cqw;
    background: var(--plastic);
    box-shadow:
      inset 0 1px 1px #ffffffa8,
      inset 0 -2px 2px #0009,
      inset -2px 0 1px #fff4,
      0 6px 10px -4px #0009;
    border-radius: 3.3cqw;
    overflow: hidden;
  }
  .box::after {
    content: '';
    position: absolute;
    inset: 0;
    background:
      linear-gradient(
        90deg,
        #0005,
        #fff5 1.6%,
        #0008 3.4%,
        #fff4 4.5%,
        transparent 6%,
        transparent 96%,
        #fff3 98%,
        #0005
      ),
      linear-gradient(125deg, #fff2 0%, transparent 38%, transparent 66%, #fff1);
    pointer-events: none;
  }
  .strip {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 12cqw;
    flex: none;
    gap: 4cqw;
    color: white;
    background: linear-gradient(100deg, #fff1, transparent), var(--strip);
    font-size: 6.2cqw;
    font-weight: 650;
    line-height: 1;
    letter-spacing: 0.11em;
    padding-inline: 5%;
  }
  .strip > span {
    text-overflow: ellipsis;
    overflow: hidden;
    white-space: nowrap;
  }
  .strip :global(.store-icon) {
    font-size: 8cqw;
  }
  .box :global(.cover) {
    flex: 1;
    min-height: 0;
    border: none;
    border-radius: 0;
  }
  .display {
    width: 49%;
    perspective: 1000px;
  }
  .display .box {
    transform: rotateY(-15deg) rotateZ(-4deg);
    transform-origin: center;
    box-shadow:
      inset 0 1px 2px #fffc,
      inset -2px -2px 2px #0008,
      1cqw 0.15cqw var(--plastic),
      1.6cqw 0.3cqw #10151a,
      2cqw 3cqw 5cqw #0008;
  }
  .disc {
    position: absolute;
    width: 132%;
    aspect-ratio: 1;
    left: 61%;
    bottom: 1%;
    border-radius: 50%;
    background:
      repeating-radial-gradient(circle, transparent 0 1px, #fff4 1.5px 2px),
      conic-gradient(
        #e8edff,
        #8d9cae 8%,
        #faf8fe 16%,
        #7cd9fb 20%,
        #b29dfb 22%,
        #ffae99 24%,
        #ffffc2 26%,
        #c4ffec 28%,
        #abbccc 32%,
        #fcfeff 40%,
        #65707e 50%,
        #fff 65%,
        #99cdee 72%,
        #c2f9fe 84%,
        #fff
      );
    box-shadow:
      0 0 0 1px #fff9,
      0 2px 0 1px #89919e,
      1cqw 4cqw 5cqw #0009;
    transform: rotate(5deg);
    mask-image: radial-gradient(circle, transparent 6%, black 6.5%);
    overflow: hidden;
  }
  .label {
    position: absolute;
    inset: 3%;
    border-radius: inherit;
    overflow: hidden;
    box-shadow: 0 0 0 1px #17212a;
  }
  .label :global(.cover),
  .cartridge :global(.cover) {
    height: 100%;
    border-radius: 0;
    border: 0;
  }
  .label :global(.store-icon) {
    font-size: 16cqw;
    margin: 11% auto auto;
  }
  .label > :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: 70% center;
  }
  .label::after {
    content: '';
    position: absolute;
    inset: 0;
    background: conic-gradient(
      #fff0,
      #fff3 12%,
      #fff0 16%,
      #fff6 25%,
      #fff0 33%,
      #0005 48%,
      #fff1 70%,
      #0006,
      #fff0
    );
  }
  .glint {
    position: absolute;
    inset: 0;
    opacity: 0;
    background: linear-gradient(
      110deg,
      transparent 28%,
      #80ebff33 40%,
      #ffffffbf 49%,
      #ffdea84d 53%,
      transparent 68%
    );
  }
  .hub {
    position: absolute;
    inset: 34%;
    border-radius: 50%;
    background:
      radial-gradient(
        circle,
        #0d151d 25%,
        #000 26%,
        #eff5fb 28%,
        #818994 30%,
        #d4dce5 34%,
        #9aaab7 52%,
        #fff 55%,
        #445461 59%,
        transparent 61%
      ),
      conic-gradient(#fff, #8794a0, #e2fbff, #5d6974, #fff);
    box-shadow:
      0 0 0 1px #000a,
      inset 0 0 0 2px #fff6;
  }
  .cartridge {
    position: absolute;
    left: 86%;
    bottom: 3%;
    width: 88%;
    height: 68%;
    transform: rotate(8deg);
    background: #3a4044;
    border-radius: 6%;
    padding: 9% 7% 14%;
    box-shadow:
      inset 2px 2px 3px #ffffff50,
      inset -2px -3px 4px #000a,
      0 5px 15px #0009;
  }
  .cartridge::after {
    content: '';
    position: absolute;
    inset: auto 12% 0;
    height: 10%;
    background: repeating-linear-gradient(
      to right,
      #292720 0 3%,
      #dcbb78 3% 8%
    );
  }
</style>
