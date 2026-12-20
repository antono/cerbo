<script lang="ts">
  /**
   * What the agent changed in a page in one turn, as a read-only word diff in
   * place of the editor (change `agent-change-diff`): removed text struck
   * through in red, added text in green, the rest as it is. The text is the
   * page's Markdown source.
   */
  import { X } from '@lucide/svelte';
  import { Button } from '#lib/components/ui/button/index.js';
  import { closeDiff } from '#lib/stores.svelte.js';
  import { diffCounts, wordDiff } from '#lib/word-diff.js';

  let { before, after }: { before: string; after: string } = $props();

  let runs = $derived(wordDiff(before, after));
  let counts = $derived(diffCounts(runs));
</script>

<div class="object-diff" data-testid="object-diff">
  <div class="bar" role="toolbar" aria-label="Agent changes">
    <span class="label">
      Changes by the agent
      {#if counts.removed === 0 && counts.added === 0}<span class="none">· no changes in the text</span>{/if}
    </span>
    <Button variant="outline" size="sm" data-testid="object-diff-close" onclick={closeDiff}>
      <X size={14} />
      Close diff
    </Button>
  </div>
  <!-- Focusable so the keyboard can scroll a long diff. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="text" data-testid="object-diff-text" tabindex="0" role="document" aria-label="Changed text">
    {#each runs as run, i (i)}{#if run.op === 'removed'}<del data-testid="diff-removed">{run.text}</del>{:else if run.op === 'added'}<ins data-testid="diff-added">{run.text}</ins>{:else}<span>{run.text}</span>{/if}{/each}
  </div>
</div>

<style>
  .object-diff {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--editor-bg);
  }

  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .label {
    font-size: 0.875rem;
    font-weight: 500;
  }

  .none {
    font-weight: 400;
    color: var(--muted-foreground);
  }

  .text {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 1rem 1.5rem 3rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    line-height: 1.6;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace;
    font-size: 0.875rem;
  }

  del {
    color: #dc2626;
    background: rgb(220 38 38 / 0.12);
    text-decoration: line-through;
  }

  ins {
    color: #16a34a;
    background: rgb(22 163 74 / 0.14);
    text-decoration: none;
  }

  :global(.dark) del {
    color: #f87171;
  }

  :global(.dark) ins {
    color: #4ade80;
  }
</style>
