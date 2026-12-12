<script lang="ts">
  import {
    trackedPlaytime,
    identity,
    lastPlayed,
    playtime,
    type Game,
  } from '../lib/model';
  import { copyPlatform } from '../lib/browsing';
  import ArtworkImage from './ArtworkImage.svelte';
  import Cover from './Cover.svelte';
  import Icon from './Icon.svelte';
  import Button from './ui/button.svelte';

  let {
    games,
    play,
    open,
    busy,
    collapsed,
    toggle,
  }: {
    games: Game[];
    play: (game: Game) => void;
    open: (game: Game) => void;
    busy: boolean;
    collapsed: boolean;
    toggle: () => void;
  } = $props();
  let choice = $state('');
  const game = $derived(
    games.find((item) => identity(item) === choice) ?? games[0],
  );
</script>

<section class="resume" aria-label="Continue playing">
  <button class="resume-toggle" aria-expanded={!collapsed} onclick={toggle}>
    <Icon name="clock" size={16} />Continue playing<Icon
      name="down"
      size={15}
    />
  </button>
  {#if !collapsed}
    <div class="resume-layout" class:single={games.length === 1}>
      <div class="feature">
        {#key identity(game)}
          <div class="backdrop" aria-hidden="true">
            {#if game.metadata.background}
              <ArtworkImage {game} kind="background" />
            {:else}
              <Cover {game} compact />
            {/if}
          </div>
        {/key}
        <div class="feature-copy">
          <div class="eyebrow">
            {copyPlatform(game)}{#if game.metadata.genres[0]}
              · {game.metadata.genres[0]}{/if}
          </div>
          <div class="featured-title" title={game.name}>{game.name}</div>
          <p>
            Last played {lastPlayed(
              game.last_launched,
            )}{#if trackedPlaytime(game)}
              · {playtime(trackedPlaytime(game))} total{/if}
          </p>
          <div class="feature-actions">
            <Button
              disabled={busy}
              aria-label={`Play ${game.name} via ${copyPlatform(game)}`}
              onclick={() => play(game)}
              ><Icon name="play" size={16} />Play</Button
            >
            <Button
              variant="secondary"
              aria-label={`Open details for ${game.name}`}
              onclick={() => open(game)}>Details</Button
            >
          </div>
        </div>
      </div>
      {#if games.length > 1}
        <div class="recent-list">
          {#each games as item (identity(item))}
            <button
              class="recent"
              aria-pressed={game === item}
              title={`Feature ${item.name} via ${copyPlatform(item)}`}
              onclick={() => (choice = identity(item))}
            >
              <span class="sr-only">Feature </span><span class="thumb"
                ><Cover game={item} compact /></span
              >
              <span class="recent-name"
                ><strong>{item.name}</strong><small
                  >{copyPlatform(item)} · {lastPlayed(
                    item.last_launched,
                  )}</small
                ></span
              >
              {#if game === item}<Icon name="play" size={15} />{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .resume {
    container-type: inline-size;
    margin: 0 0 24px;
  }
  .resume-toggle {
    display: flex;
    align-items: center;
    gap: 9px;
    font-weight: 600;
    font-size: 15px;
    background: transparent;
    padding: 0;
  }
  .resume-toggle :global(svg:first-child) {
    color: var(--accent);
  }
  .resume-toggle :global(svg:last-child) {
    color: var(--muted);
  }
  .resume-toggle[aria-expanded='false'] :global(svg:last-child) {
    transform: rotate(-90deg);
  }
  .resume-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(270px, 29%);
    gap: 16px;
    margin-top: 12px;
  }
  .resume-layout.single {
    grid-template-columns: 1fr;
  }
  .feature {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    background: #12121b;
    min-height: 224px;
    overflow: hidden;
    border-radius: var(--radius-lg);
    border: 1px solid var(--line);
    color: white;
  }
  .backdrop,
  .feature::after {
    position: absolute;
    inset: 0;
    z-index: -1;
  }
  .backdrop {
    background: radial-gradient(
      ellipse at 85% 30%,
      color-mix(in srgb, var(--accent) 40%, #161622),
      transparent 80%
    );
  }
  .backdrop :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: 65% 35%;
  }
  .backdrop :global(.cover) {
    height: 100%;
    width: 58%;
    margin-left: auto;
    border: none;
    border-radius: 0;
    mask-image: linear-gradient(to right, transparent, #000 45%);
  }
  .backdrop :global(.art-initials) {
    font-size: clamp(64px, 11cqw, 150px);
  }
  .feature::after {
    content: '';
    background:
      linear-gradient(
        90deg,
        rgba(6, 7, 13, 0.97),
        rgba(6, 7, 13, 0.79) 33%,
        rgba(6, 7, 13, 0.18) 85%
      ),
      linear-gradient(0deg, rgba(0, 0, 0, 0.5), transparent 75%);
  }
  .feature-copy {
    padding: 24px clamp(18px, 3cqw, 40px);
    width: 78%;
  }
  .eyebrow {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.05em;
    color: #e4e4eb;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .featured-title {
    margin: 6px 0;
    font-size: clamp(24px, 3.2cqw, 44px);
    font-weight: 650;
    line-height: 1.1;
    letter-spacing: -0.035em;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  p {
    font-size: 13px;
    color: #dedee4;
  }
  .feature-actions {
    display: flex;
    gap: 10px;
    margin-top: 22px;
  }
  .feature-actions :global(.primary) {
    min-width: 106px;
  }
  .feature-actions :global(.secondary) {
    background: #16161bbd;
    color: #fff;
    border-color: #ffffff45;
  }
  .feature-actions :global(.secondary:hover) {
    background: #313139;
  }
  .recent-list {
    display: grid;
    grid-auto-rows: 1fr;
    gap: 4px;
    align-content: center;
  }
  .recent {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 12px 6px 8px;
    min-width: 0;
    border-radius: var(--radius);
    background: transparent;
    text-align: left;
    border: 1px solid transparent;
  }
  .recent:hover {
    background: var(--surface);
  }
  .recent[aria-pressed='true'] {
    background: color-mix(in srgb, var(--accent) 9%, var(--surface));
    border-color: color-mix(in srgb, var(--accent) 38%, var(--line));
  }
  .recent :global(svg) {
    margin-left: auto;
    color: var(--accent);
  }
  .thumb {
    width: 30px;
    flex: none;
  }
  .thumb :global(.cover) {
    border-radius: 4px;
  }
  .recent-name {
    min-width: 0;
  }
  .recent-name > * {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  strong {
    font-size: 13px;
    font-weight: 600;
  }
  small {
    font-size: 12px;
    color: var(--muted);
    margin-top: 2px;
  }
  @container (width < 760px) {
    .resume-layout {
      grid-template-columns: 1fr;
      gap: 8px;
    }
    .feature {
      min-height: 190px;
    }
    .feature-copy {
      width: 94%;
      padding: 18px;
    }
    .recent-list {
      display: flex;
      overflow-x: auto;
      scrollbar-width: thin;
      padding: 3px;
    }
    .recent {
      flex: 1 0 114px;
      gap: 8px;
      padding: 4px;
    }
    .recent :global(svg) {
      display: none;
    }
    .thumb {
      width: 22px;
    }
    .recent-name small {
      display: none;
    }
    strong {
      font-size: 12px;
    }
  }
  @container (width < 485px) {
    .recent-list {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @media (max-height: 630px) {
    .feature {
      min-height: 144px;
    }
    .feature-copy {
      padding-block: 14px;
    }
    .feature-actions {
      margin-top: 12px;
    }
    .resume {
      margin-bottom: 16px;
    }
    .recent {
      padding-block: 2px;
    }
    .thumb {
      width: 22px;
    }
  }
</style>
