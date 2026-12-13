<script lang="ts">
  import { tick } from 'svelte';
  import {
    gameAction,
    isLaunchable,
    trackedPlaytime,
    identity,
    lastPlayed,
    playtime,
    type Game,
  } from '../lib/model';
  import { copyPlatform } from '../lib/browsing';
  import ArtworkImage from './ArtworkImage.svelte';
  import GameCase from './GameCase.svelte';
  import Icon from './Icon.svelte';
  import Button from './ui/button.svelte';

  let {
    games,
    title,
    play,
    open,
    busy,
    collapsed,
    toggle,
    browse,
  }: {
    games: Game[];
    title: string;
    play: (game: Game) => void;
    open: (game: Game) => void;
    busy: boolean;
    collapsed: boolean;
    toggle: () => void;
    browse: (game: Game) => void;
  } = $props();
  let choice = $state('');
  let primary = $state<HTMLDivElement>();
  const index = $derived(
    Math.max(
      0,
      games.findIndex((item) => identity(item) === choice),
    ),
  );
  const game = $derived(games[index]);
  const action = $derived(gameAction(game));
  const platform = $derived(
    game.target.kind === 'physical' ? game.target.platform : copyPlatform(game),
  );
  const medium = $derived(
    game.target.kind === 'physical'
      ? game.target.format
      : game.metadata.genres[0],
  );

  function cycle(step: number) {
    choice = identity(games[(index + step + games.length) % games.length]);
  }
  export async function move(step: number) {
    cycle(step);
    await tick();
    primary
      ?.querySelector<HTMLButtonElement>('button:enabled')
      ?.focus({ preventScroll: true });
    window.scrollTo(0, 0);
  }
  function navigate(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') browse(game);
    else if (event.key === 'ArrowLeft') move(-1);
    else if (event.key === 'ArrowRight') move(1);
    else return;
    event.preventDefault();
  }
  let media = $state<GameCase>();
  export function spin(launched: Game) {
    media?.spin(launched);
  }
</script>

<section class="resume" aria-label={title} class:collapsed>
  <div class="feature">
    {#if !collapsed}
      {#key identity(game)}
        <div class="backdrop" aria-hidden="true">
          {#if game.metadata.background}<ArtworkImage
              {game}
              kind="background"
            />{/if}
        </div>
        <div class="media">
          <GameCase bind:this={media} {game} display />
        </div>
      {/key}
    {/if}
    <div class="feature-copy">
      <button class="resume-toggle" aria-expanded={!collapsed} onclick={toggle}>
        {title}<Icon name="down" size={17} />
      </button>
      {#if !collapsed}
        <div class="featured-title" aria-live="polite" title={game.name}>
          {game.name}
        </div>
        <div class="metadata">
          <span>{platform}</span>
          {#if medium}<span>{medium}</span>{/if}
          {#if trackedPlaytime(game)}<span
              >{playtime(trackedPlaytime(game))} played</span
            >
          {:else if game.last_launched}<span
              >Last played {lastPlayed(game.last_launched)}</span
            >
          {:else if game.metadata.release_date}<span
              >{game.metadata.release_date}</span
            >{/if}
        </div>
        <div class="feature-actions" bind:this={primary}>
          {#if isLaunchable(game)}
            <Button
              disabled={busy}
              aria-label={`${action.verb} ${game.name} via ${platform}`}
              onkeydown={navigate}
              onclick={() => play(game)}
            >
              <Icon name={action.icon} size={19} />{action.verb}
            </Button>
          {/if}
          <Button
            variant={isLaunchable(game) ? 'secondary' : 'primary'}
            aria-label={`Open details for ${game.name}`}
            onkeydown={navigate}
            onclick={() => open(game)}
          >
            <Icon name="info" size={18} />Details
          </Button>
        </div>
        {#if games.length > 1}
          <div class="recent-list">
            <button
              aria-label="Previous game"
              onkeydown={navigate}
              onclick={() => cycle(-1)}><Icon name="back" size={18} /></button
            >
            {#each games as item (identity(item))}
              <button
                class="recent"
                aria-pressed={game === item}
                aria-label={`Feature ${item.name} via ${copyPlatform(item)}`}
                title={`Feature ${item.name} via ${copyPlatform(item)}`}
                onkeydown={navigate}
                onclick={() => (choice = identity(item))}
              ></button>
            {/each}
            <button
              aria-label="Next game"
              onkeydown={navigate}
              onclick={() => cycle(1)}><Icon name="arrow" size={18} /></button
            >
          </div>
        {/if}
      {/if}
    </div>
  </div>
</section>

<style>
  .resume {
    container-type: inline-size;
    margin: calc(-1 * var(--top-space)) calc(-1 * var(--gutter)) 12px;
  }
  :global(html[data-theme='light']) .feature {
    --bleed: 26px;
  }
  .feature {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    min-height: clamp(340px, 32cqw, 500px);
    color: white;
  }
  .backdrop,
  .feature::after {
    position: absolute;
    inset: -68px 0 calc(-1 * var(--bleed, 78px));
    pointer-events: none;
    z-index: -1;
  }
  .backdrop {
    background: #102434;
  }
  .backdrop :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 42%;
  }
  .feature::after {
    content: '';
    background:
      linear-gradient(
        to top,
        var(--background),
        color-mix(in srgb, var(--background) 86%, transparent)
          var(--bleed, 78px),
        transparent 44%
      ),
      linear-gradient(90deg, #091520f7, #091520bc 29%, #09152026 75%),
      linear-gradient(0deg, #081017a6, transparent 70%);
  }
  .media {
    --eject: 26%;
    position: absolute;
    width: clamp(320px, 35cqw, 540px);
    right: 8%;
    top: 49%;
    transform: translateY(-50%);
    filter: drop-shadow(0 16px 16px #0006);
  }
  .feature-copy {
    padding: 32px 0 38px max(5cqw, var(--gutter));
    width: 51%;
  }
  .resume-toggle {
    display: flex;
    gap: 10px;
    align-items: center;
    font-size: 14px;
    letter-spacing: 0.08em;
    font-weight: 650;
    text-transform: uppercase;
    color: #e3edf4;
    background: none;
  }
  .collapsed .feature {
    color: var(--text);
    background: none;
    min-height: auto;
  }
  .collapsed .feature::after {
    display: none;
  }
  .collapsed .feature-copy {
    padding: 20px var(--gutter) 0;
    width: 100%;
  }
  .collapsed .resume-toggle {
    color: var(--muted);
  }
  .collapsed .resume-toggle :global(svg) {
    transform: rotate(-90deg);
  }
  .featured-title {
    margin: 12px 0;
    font-size: clamp(40px, 5.6cqw, 86px);
    line-height: 1.04;
    font-weight: 700;
    letter-spacing: -0.045em;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .metadata {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    color: #eef3f8;
    font-size: clamp(14px, 1.2cqw, 18px);
  }
  .metadata span + span::before {
    content: '·';
    margin-inline: 0.7em;
  }
  .feature-actions {
    display: flex;
    gap: 12px;
    margin-top: 30px;
  }
  .feature-actions :global(button) {
    min-height: 48px;
    font-size: 16px;
    font-weight: 650;
    min-width: 124px;
    gap: 10px;
  }
  .feature-actions :global(.primary) {
    min-width: 154px;
  }
  .feature-actions :global(.primary .lucide-play) {
    fill: currentColor;
  }
  .feature-actions :global(.secondary) {
    color: white;
    backdrop-filter: blur(12px) saturate(1.25);
    background: linear-gradient(#ffffff30, #ffffff14);
    border-color: #ffffff40;
  }
  .feature-actions :global(.secondary:hover) {
    background: #ffffff42;
  }
  .recent-list {
    display: flex;
    align-items: center;
    margin: 18px 0 0 -8px;
  }
  .recent-list button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    background: none;
    color: #fff;
    border-radius: 5px;
  }
  .recent-list button:hover {
    backdrop-filter: blur(12px) saturate(1.25);
    background: linear-gradient(#ffffff30, #ffffff14);
  }
  .recent-list .recent {
    width: 26px;
  }
  .recent::before {
    content: '';
    width: 18px;
    height: 4px;
    border-radius: 4px;
    background: #ffffff60;
  }
  .recent[aria-pressed='true']::before {
    background: white;
  }
  @container (width < 840px) {
    .media {
      --eject: 15%;
      width: 41cqw;
      right: 4%;
    }
    .feature {
      min-height: 286px;
    }
    .feature-copy {
      padding-block: 24px 32px;
      width: 54%;
    }
    .feature-actions {
      margin-top: 20px;
    }
    .feature-actions :global(button),
    .feature-actions :global(.primary) {
      min-width: 108px;
      min-height: 42px;
      font-size: 14px;
    }
    .resume-toggle {
      font-size: 12px;
    }
    .metadata {
      font-size: 13px;
    }
    .recent-list {
      margin-top: 10px;
    }
  }
  @container (width < 550px) {
    .feature {
      --bleed: 22px;
      min-height: 0;
    }
    .feature-copy {
      width: 100%;
      padding: 24px var(--gutter) 26px;
    }
    .featured-title {
      font-size: clamp(25px, 7.8cqw, 40px);
      margin: 10px 0;
      width: 54%;
    }
    .metadata {
      width: 52%;
    }
    .metadata span:nth-child(3) {
      display: none;
    }
    .media {
      width: 40cqw;
      top: 20px;
      transform: none;
    }
    .feature-actions {
      margin-top: max(28px, calc(32cqw - 74px));
    }
    .feature-actions :global(button) {
      flex: 1;
    }
    .recent-list {
      justify-content: center;
      margin: 8px 0 -10px;
    }
    .feature::after {
      background:
        linear-gradient(0deg, var(--background), transparent 34%),
        linear-gradient(90deg, #091520ee, #09152045),
        linear-gradient(0deg, #091520db, transparent);
    }
  }
  @media (max-height: 640px) and (min-width: 801px) {
    .feature {
      min-height: 240px;
    }
    .feature-copy {
      padding-block: 20px;
    }
    .featured-title {
      font-size: 40px;
    }
    .feature-actions {
      margin-top: 14px;
    }
    .recent-list {
      margin-top: 8px;
    }
    .media {
      max-width: 264px;
    }
  }
  @media (prefers-reduced-transparency: reduce) {
    .feature-actions :global(.secondary) {
      background: #293744;
    }
  }
</style>
