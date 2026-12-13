<script lang="ts">
  import ActivityPanel from './ActivityPanel.svelte';
  import type { Game, Progress } from '../lib/model';
  import {
    gameAction,
    identity,
    trackedPlaytime,
    gamePassPlans,
    isLaunchable,
    lastPlayed,
    playtime,
    isConsoleOnly,
    source,
  } from '../lib/model';
  import ArtworkImage from './ArtworkImage.svelte';
  import GameCase from './GameCase.svelte';
  import Button from './ui/button.svelte';
  import Icon from './Icon.svelte';
  let {
    children,
    saveActivity,
    game,
    cover,
    close,
    play,
    favorite,
    edit,
    artwork,
    metadata,
    remove,
    hidden,
    busy,
    openLink,
  }: {
    children: import('svelte').Snippet;
    saveActivity: (progress: Progress, minutes: number | null) => Promise<void>;
    game: Game;
    cover: string | null;
    close: () => void;
    play: () => void;
    favorite: () => void;
    edit: () => void;
    artwork: () => void;
    metadata: () => void;
    remove: () => void;
    hidden: () => void;
    busy: boolean;
    openLink: (index: number) => void;
  } = $props();
  const action = $derived(gameAction(game));
  let media = $state<GameCase>();
  export function spin(launched: Game) {
    media?.spin(launched);
  }
</script>

<section class="game-details" aria-label={`${game.name} details`}>
  <Button
    variant="icon"
    class="detail-hero-close"
    onclick={close}
    aria-label="Close game details"><Icon name="close" /></Button
  >
  {#if game.metadata.background}<div class="detail-hero">
      <ArtworkImage {game} kind="background" />
      <div class="detail-hero-scrim" aria-hidden="true"></div>
      <span class="detail-hero-source">{source(game)}</span>
    </div>{/if}
  <div class="detail-identity" class:no-hero={!game.metadata.background}>
    <div class="detail-cover">
      {#key identity(game)}
        <GameCase bind:this={media} {game} url={cover} display />
      {/key}
    </div>
    <div class="detail-heading">
      {#if game.metadata.logo}<div class="detail-logo">
          <ArtworkImage {game} kind="logo" />
        </div>{/if}

      <div class="detail-title">
        <h2>{game.name}</h2>
        <Button
          variant="icon"
          class={game.favorite ? 'is-favorite' : ''}
          onclick={favorite}
          aria-label={game.favorite
            ? 'Remove from favorites'
            : 'Add to favorites'}
          aria-pressed={game.favorite}><Icon name="heart" /></Button
        >
      </div>
      <p class="detail-subtitle">
        {game.metadata.developers.join(', ') || source(game)}{game.metadata
          .release_date
          ? ` / ${game.metadata.release_date}`
          : ''}
      </p>
      {#if game.metadata.genres.length}<div class="tags">
          {#each game.metadata.genres as genre}<span>{genre}</span>{/each}
        </div>{/if}
    </div>
  </div>
  {@render children()}
  <Button
    variant={isLaunchable(game) ? 'primary' : 'secondary'}
    class="play-button"
    disabled={busy || !isLaunchable(game)}
    title={action.label}
    onclick={play}><Icon name={action.icon} />{action.label}</Button
  >
  {#if game.target.kind === 'xbox_store' && game.target.console_only}
    <p class="field-hint">
      This edition is for Xbox consoles. It cannot be installed on Windows.
    </p>
  {/if}
  {#if game.target.kind === 'xbox_store' && game.target.account_owned}
    <p class="field-hint">Owned on Xbox</p>
  {/if}
  {#if game.target.kind === 'xbox_store' && game.target.game_pass && game.target.game_pass_plans?.length}
    <p class="field-hint">
      Listed on {game.target.game_pass_plans
        .map((plan) => gamePassPlans[plan])
        .join(', ')}. Xbox checks your subscription.
    </p>
  {:else if game.target.kind === 'game_pass'}<p class="field-hint">
      Catalog listing only. The Xbox app checks your subscription and whether
      this game is available on your plan.
    </p>{/if}
  <div class="detail-columns">
    <div class="detail-main">
      {#key identity(game)}<ActivityPanel {game} save={saveActivity} />{/key}
      <h3 class="detail-section">About</h3>
      {#if game.metadata.description}<p class="description">
          {game.metadata.description}
        </p>{:else}<p class="description muted">
          Add a description and artwork by finding this game’s metadata.
        </p>{/if}
      {#if game.metadata.tags.length}<div class="tags">
          {#each game.metadata.tags as tag}<span>{tag}</span>{/each}
        </div>{/if}
    </div>
    <div class="detail-side">
      <h3 class="detail-section">Information</h3>
      <dl class="detail-stats">
        {#if game.target.kind === 'physical'}
          <div>
            <dt>Platform</dt>
            <dd>{game.target.platform}</dd>
          </div>
          <div>
            <dt>Format</dt>
            <dd>{game.target.format}</dd>
          </div>
        {/if}
        {#if game.target.kind !== 'physical'}
          <div>
            <dt>Playtime</dt>
            <dd>{playtime(trackedPlaytime(game))}</dd>
          </div>
        {/if}
        {#if game.metadata.achievements}
          <div>
            <dt>Achievements</dt>
            <dd>
              {game.metadata.achievements[0]} / {game.metadata.achievements[1]}
            </dd>
          </div>
        {/if}
        <div>
          <dt>Last played</dt>
          <dd>{lastPlayed(game.last_launched)}</dd>
        </div>
        <div>
          <dt>Availability</dt>
          <dd>
            {game.target.kind === 'physical'
              ? 'Physical copy'
              : isConsoleOnly(game)
                ? 'Console only'
                : game.installed === true
                  ? 'Installed'
                  : game.installed === false
                    ? 'Not installed'
                    : 'Not checked'}
          </dd>
        </div>
        {#if game.metadata.critic_score !== null}<div>
            <dt>Critic score</dt>
            <dd>{game.metadata.critic_score}/100</dd>
          </div>{/if}
        {#if game.metadata.series}<div>
            <dt>Series</dt>
            <dd>{game.metadata.series}</dd>
          </div>{/if}
      </dl>
      <dl class="metadata-facts">
        {#if game.metadata.publishers.length}<div>
            <dt>Publisher</dt>
            <dd>{game.metadata.publishers.join(', ')}</dd>
          </div>{/if}
        {#if game.metadata.features.length}<div>
            <dt>Features</dt>
            <dd>{game.metadata.features.join(', ')}</dd>
          </div>{/if}
        {#if game.metadata.age_rating}<div>
            <dt>Age rating</dt>
            <dd>{game.metadata.age_rating}</dd>
          </div>{/if}
      </dl>
      {#each game.metadata.links as link, index}<Button
          variant="ghost"
          class="store-link"
          onclick={() => openLink(index)}>Open store page</Button
        >{/each}
      {#if Object.keys(game.metadata.sources).length}<details
          class="attribution"
        >
          <summary>Metadata sources</summary
          >{#each Object.entries(game.metadata.sources) as [field, provider]}<p>
              {field.replaceAll('_', ' ')}: {provider}
            </p>{/each}
        </details>{/if}
    </div>
  </div>
  <h3 class="detail-section">Manage</h3>
  <div class="detail-actions">
    <Button variant="secondary" onclick={edit}
      ><Icon name="edit" />Edit game</Button
    ><Button variant="secondary" onclick={artwork}
      ><Icon name="image" />Artwork</Button
    ><Button variant="secondary" onclick={metadata}
      ><Icon name="refresh" />Find metadata</Button
    ><Button variant="ghost" onclick={hidden}
      ><Icon name="eye" />{game.hidden
        ? 'Restore to library'
        : 'Hide from library'}</Button
    >{#if game.target.kind === 'executable' || game.target.kind === 'physical'}<Button
        variant="danger"
        onclick={remove}>Remove from library</Button
      >{/if}
  </div>
</section>
