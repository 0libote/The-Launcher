<script lang="ts">
  import { untrack } from 'svelte';
  import {
    progressLabels,
    playtime,
    type Game,
    type Progress,
  } from '../lib/model';
  import Button from './ui/button.svelte';
  import Icon from './Icon.svelte';
  let {
    game,
    save,
  }: {
    game: Game;
    save: (progress: Progress, minutes: number | null) => Promise<void>;
  } = $props();
  const activity = $derived(game.metadata.activity);
  let progress = $state<Progress>(
    untrack(() => game.metadata.activity?.progress ?? 'unsorted'),
  );
  let minutes = $state<number | undefined>();
  let pending = $state(false);
  let feedback = $state('');
  let failure = $state('');
  const date = new Intl.DateTimeFormat(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (pending) return;
    failure = '';
    feedback = '';
    pending = true;
    try {
      await save(progress, minutes ?? null);
      feedback = minutes ? 'Session logged' : 'Progress saved';
      minutes = undefined;
    } catch (e) {
      failure = String(e);
    } finally {
      pending = false;
    }
  }
</script>

<section class="activity" aria-label="Game activity">
  <h3 class="detail-section">Activity</h3>
  <div class="metrics">
    <span
      ><Icon name="clock" size={15} />{playtime(activity?.tracked_seconds ?? 0)} logged</span
    >
    <span
      >{activity?.launches ?? 0}
      {(activity?.launches ?? 0) === 1 ? 'launch' : 'launches'}</span
    >
    {#if game.metadata.playtime_seconds != null}<span
        >{playtime(game.metadata.playtime_seconds)} from store</span
      >{/if}
  </div>
  <form
    onsubmit={submit}
    oninput={() => {
      feedback = '';
      failure = '';
    }}
  >
    <label
      >Progress<select disabled={pending} bind:value={progress}>
        {#each Object.entries(progressLabels) as [key, label]}<option
            value={key}>{label}</option
          >{/each}
      </select></label
    >
    <label
      >Log minutes<input
        disabled={pending}
        type="number"
        placeholder="Optional"
        min="1"
        step="1"
        max="1440"
        bind:value={minutes}
      /></label
    >
    <Button
      variant="secondary"
      disabled={pending ||
        (!minutes && progress === (activity?.progress ?? 'unsorted'))}
      >{minutes ? 'Log session' : 'Save progress'}</Button
    >
  </form>
  {#if feedback}<p role="status">{feedback}</p>{/if}
  {#if failure}<p role="alert" class="danger">{failure}</p>{/if}
  <details>
    <summary>Session history ({activity?.sessions.length ?? 0})</summary>
    <p class="field-hint">
      The latest 30 entries for this copy. On Windows, keep The Launcher open to
      time games started elsewhere. Refresh your libraries to update install
      folders. Store requests stay untimed until a matching game is detected.
      Log minutes for a session ending now. Playtime uses the larger of the
      store and local totals.
    </p>
    {#each activity?.sessions ?? [] as session}
      <div class="session">
        <span>{date.format(session.started_at * 1000)}</span>
        <span
          >{session.origin === 'store'
            ? 'Store launch'
            : session.origin === 'manual'
              ? 'Manual'
              : session.origin === 'detected'
                ? 'Detected'
                : 'Direct'}</span
        >
        <strong
          >{session.seconds === null ? '—' : playtime(session.seconds)}</strong
        >
      </div>
    {/each}
  </details>
</section>

<style>
  .activity {
    border-bottom: 1px solid var(--line);
    margin-bottom: 18px;
  }
  .metrics,
  .metrics span,
  form,
  .session {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    align-items: center;
  }
  .metrics,
  .session,
  p {
    font-size: 12px;
    color: var(--muted);
  }
  .metrics span {
    gap: 5px;
  }
  .metrics {
    margin: 10px 0 14px;
    column-gap: 16px;
  }
  .metrics :global(svg) {
    color: var(--accent);
  }
  form {
    align-items: flex-end;
  }
  label {
    margin: 0;
    min-width: 0;
    flex: 1 1 122px;
    gap: 5px;
    font-size: 12px;
  }
  input,
  select {
    width: 100%;
    height: 36px;
    font-size: 13px;
  }
  p[role] {
    margin-top: 8px;
  }
  p.danger {
    color: var(--danger);
  }
  .session {
    padding: 8px 0;
    border-top: 1px solid var(--line);
    justify-content: space-between;
  }
  .session strong {
    font-weight: 500;
    color: var(--text);
  }
</style>
