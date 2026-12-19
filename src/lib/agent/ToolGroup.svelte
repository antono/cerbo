<script lang="ts">
  /**
   * Tool calls that follow each other, as one line (change
   * `group-tool-calls`): a brain spinner and the running call while one
   * runs, else a check or a cross with the count. A tap opens the dense list
   * of calls; one call is open at a time.
   */
  import { Check, ChevronRight, X } from 'lucide-svelte';
  import BrainSpinner from './BrainSpinner.svelte';
  import ToolRow from './ToolRow.svelte';
  import { toolGroupSummary, type TitleOf, type ToolItem } from './feed';

  let { tools, titleOf }: { tools: ToolItem[]; titleOf?: TitleOf } = $props();

  let expanded = $state(false);
  /** The call whose details are open: at most one. */
  let openId = $state<string | null>(null);
  let summary = $derived(toolGroupSummary(tools));

  function toggleCall(id: string) {
    openId = openId === id ? null : id;
  }
</script>

<div class="group" data-testid="agent-tools" data-running={summary.running} data-failed={summary.failed} data-count={tools.length} data-open={expanded}>
  <button class="line" data-testid="agent-tools-toggle" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
    <span class="chevron" aria-hidden="true"><ChevronRight size={12} /></span>
    {#if summary.running}
      <BrainSpinner size={14} label="Running" />
    {:else if summary.failed > 0}
      <span class="state failed" role="img" aria-label="Some failed"><X size={13} /></span>
    {:else}
      <span class="state done" role="img" aria-label="Done"><Check size={13} /></span>
    {/if}
    <span class="text" data-testid="agent-tools-summary">{summary.text}</span>
  </button>
  {#if expanded}
    <div class="list" data-testid="agent-tools-list">
      {#each tools as tool (tool.id)}
        <ToolRow item={tool} {titleOf} open={openId === tool.id} onToggle={() => toggleCall(tool.id)} />
      {/each}
    </div>
  {/if}
</div>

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

  /* Dense: the calls follow each other without gaps, split by a hairline. */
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
