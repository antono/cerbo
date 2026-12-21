<script lang="ts">
  /**
   * A change to an object — what the agent did in one turn, what a commit
   * did (History's Preview) — as a read-only word diff in place of its editor
   * or viewer (spec `object-types`): removed text struck through in red,
   * added text in green, the rest as it is. Each text file the change
   * touched is shown as its source (a note's Markdown, a database's schema
   * and CSV tables); with more than one, each has a heading.
   */
  import { X } from '@lucide/svelte';
  import { Button } from '#lib/components/ui/button/index.js';
  import { closeDiff } from '#lib/stores.svelte.js';
  import { diffCounts, wordDiff } from '#lib/word-diff.js';
  import { fileHeading, type DiffFile } from '#lib/object-types.js';

  let { files, title }: { files: DiffFile[]; title: string } = $props();

  let shown = $derived(
    files.map((file) => {
      const runs = file.tooLarge ? [] : wordDiff(file.before, file.after);
      return { file, runs, counts: diffCounts(runs) };
    }),
  );
  let unchanged = $derived(shown.every((f) => !f.file.tooLarge && f.counts.removed === 0 && f.counts.added === 0));
  let headed = $derived(shown.length > 1);
</script>

<div class="object-diff" data-testid="object-diff">
  <div class="bar" role="toolbar" aria-label="Changes">
    <span class="label" data-testid="object-diff-title">
      {title}
      {#if unchanged}<span class="none">· no changes in the text</span>{/if}
    </span>
    <Button variant="outline" size="sm" data-testid="object-diff-close" onclick={closeDiff}>
      <X size={14} />
      Close diff
    </Button>
  </div>
  <!-- Focusable so the keyboard can scroll a long diff. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="text" data-testid="object-diff-text" tabindex="0" role="document" aria-label="Changed text">
    {#each shown as { file, runs } (file.path)}
      <section class="file" data-testid="object-diff-file" data-path={file.path}>
        {#if headed}<h3 class="file-heading" data-testid="object-diff-file-heading">{fileHeading(file.path)}</h3>{/if}
        {#if file.tooLarge}
          <p class="none" data-testid="object-diff-too-large">This file is too large to show its changes.</p>
        {:else}
          <div class="runs">{#each runs as run, i (i)}{#if run.op === 'removed'}<del data-testid="diff-removed">{run.text}</del>{:else if run.op === 'added'}<ins data-testid="diff-added">{run.text}</ins>{:else}<span>{run.text}</span>{/if}{/each}</div>
        {/if}
      </section>
    {/each}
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
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  }

  .file + .file {
    margin-top: 1.5rem;
  }

  .file-heading {
    margin: 0 0 0.5rem;
    font-size: 0.8125rem;
    font-weight: 600;
    color: var(--muted-foreground);
  }

  .runs {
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
