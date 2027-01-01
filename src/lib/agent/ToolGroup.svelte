<script lang="ts">
  /**
   * Tool calls, thoughts and changed objects that follow each other, as one
   * line (changes `group-tool-calls`, `thinking-in-tool-group`,
   * `changes-in-tool-group`): a brain spinner and what runs now, else a check
   * or a cross with the counts. A tap opens the dense list of steps; one step
   * is open at a time. A changed object alone is its row, with no line above.
   */
  import { Brain, Check, ChevronRight, X } from 'lucide-svelte';
  import BrainSpinner from './BrainSpinner.svelte';
  import ChangeRow from './ChangeRow.svelte';
  import ThoughtRow from './ThoughtRow.svelte';
  import ToolRow from './ToolRow.svelte';
  import { toolGroupSummary, type StepItem, type TitleOf } from './feed';

  let {
    steps,
    thinking = false,
    titleOf,
  }: {
    steps: StepItem[];
    /** The newest step is a thought the agent is still in. */
    thinking?: boolean;
    titleOf?: TitleOf;
  } = $props();

  let expanded = $state(false);
  /** The feed key of the step whose details are open: at most one. */
  let openKey = $state<number | null>(null);
  let summary = $derived(toolGroupSummary(steps, thinking));
  /** The one changed object that is all of the group. */
  let lone = $derived(steps.length === 1 && steps[0].kind === 'page' ? steps[0] : null);

  function toggleGroup() {
    expanded = !expanded;
    // A thought alone: its row would only repeat the line, so show the text.
    if (expanded && steps.length === 1 && steps[0].kind === 'thought') openKey = steps[0].key;
  }

  function toggleStep(key: number) {
    openKey = openKey === key ? null : key;
  }
</script>

{#if lone}
  <div class="group" data-testid="agent-change">
    <ChangeRow item={lone} {titleOf} />
  </div>
{:else}
  <div class="group" data-testid="agent-tools" data-running={summary.running} data-failed={summary.failed} data-count={summary.calls} data-changed={summary.changed} data-open={expanded}>
    <button class="line" data-testid="agent-tools-toggle" aria-expanded={expanded} onclick={toggleGroup}>
      <span class="chevron" aria-hidden="true"><ChevronRight size={12} /></span>
      {#if summary.running}
        <BrainSpinner size={14} label="Running" />
      {:else if summary.failed > 0}
        <span class="state failed" role="img" aria-label="Some failed"><X size={13} /></span>
      {:else if summary.calls === 0 && summary.changed === 0}
        <span class="state" aria-hidden="true"><Brain size={13} /></span>
      {:else}
        <span class="state done" role="img" aria-label="Done"><Check size={13} /></span>
      {/if}
      <span class="text" data-testid="agent-tools-summary">{summary.text}</span>
    </button>
    {#if expanded}
      <div class="list" data-testid="agent-tools-list">
        {#each steps as step (step.key)}
          {#if step.kind === 'tool'}
            <ToolRow item={step} {titleOf} open={openKey === step.key} onToggle={() => toggleStep(step.key)} />
          {:else if step.kind === 'page'}
            <ChangeRow item={step} {titleOf} />
          {:else}
            <ThoughtRow item={step} open={openKey === step.key} onToggle={() => toggleStep(step.key)} />
          {/if}
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .group {
    min-width: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: 0.75rem;
    color: var(--muted-foreground);
    overflow: hidden;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    width: 100%;
    min-width: 0;
    padding: 0.3rem 0.5rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .line:hover,
  .line:focus-visible {
    background: var(--accent-hover);
    outline: none;
  }

  .chevron {
    display: inline-flex;
    transition: transform 120ms ease;
  }

  .group[data-open='true'] .chevron {
    transform: rotate(90deg);
  }

  .state {
    display: inline-flex;
  }

  .state.done {
    color: var(--success, #16a34a);
  }

  .state.failed {
    color: var(--destructive, #dc2626);
  }

  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Dense: the steps follow each other without gaps, split by a hairline. */
  .list {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--border);
  }

  .list > :global(* + *) {
    border-top: 1px solid var(--border);
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
