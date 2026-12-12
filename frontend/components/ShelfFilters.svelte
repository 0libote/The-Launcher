<script lang="ts">
  import { untrack } from 'svelte';
  import { progressLabels, filterGames, source, type Game } from '../lib/model';
  import { groupCopies, representatives } from '../lib/browsing';
  import { emptyRules, shelfGames, type Shelf } from '../lib/shelves';
  import Modal from './Modal.svelte';
  import Button from './ui/button.svelte';
  import Icon from './Icon.svelte';

  let {
    games,
    current,
    shelves,
    separate,
    apply,
    remove,
    close,
  }: {
    games: Game[];
    current: Shelf;
    shelves: Shelf[];
    separate: boolean;
    apply: (draft: Shelf, save: boolean) => void;
    remove: () => void;
    close: () => void;
  } = $props();
  let draft = $state<Shelf>(untrack(() => $state.snapshot(current)));
  draft.rules.progress ??= '';
  let error = $state('');
  let confirmDelete = $state(false);
  const pool = $derived(filterGames(games, draft.collection, '', 'added'));
  const platforms = $derived(
    [...new Set([...pool.map(source), ...current.rules.platforms])].sort(),
  );
  function values(key: 'genres' | 'tags', selected: string) {
    return [
      ...new Set(
        [...pool.flatMap((game) => game.metadata[key]), selected].filter(
          Boolean,
        ),
      ),
    ].sort((a, b) => a.localeCompare(b));
  }
  const genres = $derived(values('genres', current.rules.genre));
  const tags = $derived(values('tags', current.rules.tag));
  const matches = $derived(shelfGames(games, draft));
  const total = $derived(
    separate
      ? matches.length
      : representatives(matches, groupCopies(matches), null).length,
  );
  function save() {
    const name = draft.name.trim();
    if (!name) {
      error = 'Enter a name to save this collection.';
      return;
    }
    if (
      shelves.some(
        (s) =>
          s.name !== current.name &&
          s.name.toLowerCase() === name.toLowerCase(),
      )
    ) {
      error = 'A collection with this name already exists.';
      return;
    }
    apply({ ...$state.snapshot(draft), name }, true);
  }
  function reset() {
    draft.rules = emptyRules();
    draft.installedOnly = false;
    draft.query = '';
    draft.xboxFilter = 'all';
    draft.gamePassPlan = 'all';
    error = '';
  }
</script>

<Modal title="Library filters" {close} {error}>
  <form
    onsubmit={(event) => {
      event.preventDefault();
      apply($state.snapshot(draft), false);
    }}
  >
    <div class="scope">
      <strong>{draft.collection}</strong><Button
        variant="ghost"
        type="button"
        onclick={reset}>Reset filters</Button
      >
    </div>
    <label
      >Search text<input
        bind:value={draft.query}
        placeholder="Title, series, developer or keyword"
      /></label
    >
    {#if platforms.length > 1}
      <fieldset>
        <legend>Platforms</legend>
        <div class="platforms">
          {#each platforms as platform}
            <label class:checked={draft.rules.platforms.includes(platform)}>
              <input
                type="checkbox"
                value={platform}
                bind:group={draft.rules.platforms}
              />{platform}
            </label>
          {/each}
        </div>
      </fieldset>
    {/if}
    <div class="form-row">
      <label
        >Genre<select bind:value={draft.rules.genre}
          ><option value="">Any genre</option>{#each genres as genre}<option
              >{genre}</option
            >{/each}</select
        ></label
      >
      <label
        >Tag<select bind:value={draft.rules.tag}
          ><option value="">Any tag</option>{#each tags as tag}<option
              >{tag}</option
            >{/each}</select
        ></label
      >
    </div>
    <div class="form-row">
      <label
        >Play history<select bind:value={draft.rules.history}
          ><option value="any">Any history</option><option value="played"
            >Played</option
          ><option value="unplayed">No recorded play</option></select
        ></label
      >
      {#if draft.collection !== 'Physical' && draft.collection !== 'Xbox'}
        <label
          >Availability<select
            value={draft.installedOnly
              ? 'installed'
              : draft.rules.uninstalled
                ? 'missing'
                : 'all'}
            onchange={(e) => {
              draft.installedOnly = e.currentTarget.value === 'installed';
              draft.rules.uninstalled = e.currentTarget.value === 'missing';
            }}
          >
            <option value="all">Any availability</option><option
              value="installed">Installed</option
            ><option value="missing">Not installed</option>
          </select></label
        >
      {/if}
    </div>
    <label
      >Game progress<select bind:value={draft.rules.progress}>
        <option value="">Any progress</option>
        {#each Object.entries(progressLabels) as [key, label]}<option
            value={key}>{label}</option
          >{/each}
      </select></label
    >
    {#if draft.collection !== 'Favorites'}<label class="check-label"
        ><input type="checkbox" bind:checked={draft.rules.favorite} />Favorites
        only</label
      >{/if}
    <hr />
    <label
      >Collection name<input
        maxlength="64"
        bind:value={draft.name}
        placeholder="e.g. Co-op nights"
      /></label
    >
    <p class="field-hint">
      Saved collections appear in the sidebar and update when games match these
      filters. Your current sort order is saved too.
    </p>
    {#if current.name}
      {#if confirmDelete}
        <p>Remove this collection? Your games will stay in the library.</p>
        <Button type="button" variant="danger" onclick={remove}
          >Confirm removal</Button
        >
        <Button
          type="button"
          variant="ghost"
          onclick={() => (confirmDelete = false)}>Keep collection</Button
        >
      {:else}
        <Button
          type="button"
          variant="danger"
          onclick={() => (confirmDelete = true)}>Remove collection</Button
        >
      {/if}
    {/if}
    <div class="form-actions">
      <span aria-live="polite">{total} {total === 1 ? 'game' : 'games'}</span>
      <Button variant="secondary" type="button" onclick={save}
        ><Icon name="bookmark" size={16} />{current.name
          ? 'Update collection'
          : 'Save collection'}</Button
      >
      <Button>Apply filters</Button>
    </div>
  </form>
</Modal>

<style>
  .scope,
  .platforms {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .platforms {
    justify-content: flex-start;
  }
  legend {
    font-size: 13px;
    color: var(--muted);
    margin-bottom: 8px;
  }
  .platforms label {
    flex-direction: row;
    align-items: center;
    font-size: 12px;
    margin: 0;
    padding: 6px 9px;
    cursor: pointer;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .platforms label.checked {
    color: var(--text);
    border-color: var(--accent);
  }
  .platforms input {
    width: 13px;
    height: 13px;
  }
  .form-actions span {
    margin-right: auto;
    align-self: center;
    color: var(--muted);
    font-size: 13px;
  }
  select {
    width: 100%;
    text-overflow: ellipsis;
  }
  .form-row label {
    margin-block: 10px;
  }
</style>
