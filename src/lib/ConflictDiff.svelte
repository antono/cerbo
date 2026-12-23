<script lang="ts">
  /**
   * One text conflict as a diff (change `sync-conflict-review`; spec
   * `vault-git` "Conflicts stop sync"): the page as git merged it, cut to the
   * lines around each disputed place. In a place this machine's words are
   * struck through and the remote's marked as added; Accept takes the
   * remote's text, Reject keeps this machine's, Keep both keeps the two. A
   * decided place shows the text it gives and can be undone. Once every place
   * is decided, Use this text hands the resolved page to `onresolve`.
   */
  import { Check, Undo2, X } from 'lucide-svelte';
  import { chosenText, context, placeCount, resolvedText, segmentsOf, type Choice } from './conflict-hunks';
  import { wordDiff } from './word-diff';
  import type { Conflict } from './git-sync';

  let {
    conflict,
    disabled = false,
    onresolve,
  }: {
    conflict: Conflict;
    disabled?: boolean;
    onresolve: (text: string) => void;
  } = $props();

  const segments = $derived(segmentsOf(conflict));
  const total = $derived(placeCount(segments));
  let choices = $state<(Choice | null)[]>([]);

  const decided = $derived(choices.filter(Boolean).length);
  const result = $derived(resolvedText(segments, choices));

  /** Each segment with the number of its place, and merged text cut to its context. */
  const shown = $derived.by(() => {
    let place = 0;
    return segments.map((segment, i) => {
      if (segment.type === 'conflict') {
        return { segment, place: place++, runs: wordDiff(segment.local, segment.remote), cut: null };
      }
      return { segment, place: -1, runs: [], cut: context(segment.text, i > 0, i < segments.length - 1) };
    });
  });

  const CHOICE_LABEL: Record<Choice, string> = {
    remote: 'Accepted: the remote’s text',
    local: 'Rejected: this machine’s text kept',
    both: 'Both kept',
  };

  function choose(place: number, choice: Choice | null) {
    const next = Array.from({ length: total }, (_, i) => choices[i] ?? null);
    next[place] = choice;
    choices = next;
  }

  /** Without the last line break, which would show as an empty line. */
  function trim(text: string): string {
    return text.replace(/\n$/, '');
  }

  function use() {
    if (result !== null) onresolve(result);
  }
</script>

<div class="conflict-diff" data-testid="conflict-diff" data-places={total} data-decided={decided}>
  <div class="legend">
    <span><del>this machine’s</del> <ins>the remote’s</ins></span>
    <span data-testid="conflict-diff-progress">{decided} of {total} decided</span>
  </div>
  <!-- Focusable so the keyboard can scroll a long diff. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="text" data-testid="conflict-diff-text" tabindex="0" role="document" aria-label="Conflicting text of {conflict.title}">
    {#each shown as { segment, place, runs, cut }, i (i)}
      {#if segment.type === 'same' && cut}
        {#if cut.head}<div class="same">{trim(cut.head)}</div>{/if}
        {#if cut.hidden > 0}
          <div class="hidden-lines" data-testid="conflict-diff-hidden">⋯ {cut.hidden} unchanged {cut.hidden === 1 ? 'line' : 'lines'}</div>
        {/if}
        {#if cut.tail}<div class="same">{trim(cut.tail)}</div>{/if}
      {:else if segment.type === 'conflict'}
        {@const choice = choices[place] ?? null}
        <section class="place" class:decided={choice !== null} data-testid="conflict-place" data-place={place} data-choice={choice ?? ''} aria-label="Conflict {place + 1} of {total}">
          <div class="place-bar">
            <span class="place-name">
              Conflict {place + 1} of {total}{#if choice} · <span data-testid="conflict-place-state">{CHOICE_LABEL[choice]}</span>{/if}
            </span>
            <div class="place-buttons">
              {#if choice}
                <button type="button" class="secondary-btn" data-testid="conflict-place-undo" {disabled} onclick={() => choose(place, null)}>
                  <Undo2 size={14} /> Undo
                </button>
              {:else}
                <button type="button" class="secondary-btn accept" data-testid="conflict-place-accept" title="Take the remote’s text here" {disabled} onclick={() => choose(place, 'remote')}>
                  <Check size={14} /> Accept
                </button>
                <button type="button" class="secondary-btn reject" data-testid="conflict-place-reject" title="Keep this machine’s text here" {disabled} onclick={() => choose(place, 'local')}>
                  <X size={14} /> Reject
                </button>
                <button type="button" class="secondary-btn" data-testid="conflict-place-both" title="Keep this machine’s text, then the remote’s" {disabled} onclick={() => choose(place, 'both')}>
                  Keep both
                </button>
              {/if}
            </div>
          </div>
          {#if choice}
            <div class="runs chosen" data-testid="conflict-place-text">{trim(chosenText(segment, choice)) || ' '}</div>
          {:else}
            <div class="runs" data-testid="conflict-place-text">{#each runs as run, r (r)}{#if run.op === 'removed'}<del data-testid="diff-removed">{run.text}</del>{:else if run.op === 'added'}<ins data-testid="diff-added">{run.text}</ins>{:else}<span>{run.text}</span>{/if}{/each}</div>
          {/if}
        </section>
      {/if}
    {/each}
  </div>
  <div class="use">
    {#if result === null}
      <span class="hint" data-testid="conflict-diff-undecided">Decide every conflict to use the text.</span>
    {/if}
    <button type="button" class="primary-btn" data-testid="conflict-diff-use" disabled={disabled || result === null} onclick={use}>Use this text</button>
  </div>
</div>

<style>
  .conflict-diff {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-width: 0;
  }
  .legend {
    display: flex;
    justify-content: space-between;
    gap: 0.75rem;
    flex-wrap: wrap;
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
  .text {
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--sidebar-bg);
    max-height: 22rem;
    overflow-y: auto;
    padding: 0.5rem 0.6rem;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .same,
  .runs {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    line-height: 1.55;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, 'Liberation Mono', monospace;
    font-size: 0.8rem;
  }
  .same {
    color: var(--muted-foreground);
  }
  .hidden-lines {
    font-size: 0.75rem;
    color: var(--muted-foreground);
    text-align: center;
    border-block: 1px dashed var(--border);
    padding: 0.1rem 0;
  }
  .place {
    border: 1px solid #d97706;
    border-radius: var(--radius, 8px);
    background: var(--bg);
    display: flex;
    flex-direction: column;
  }
  .place.decided {
    border-color: var(--border);
  }
  .place-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    flex-wrap: wrap;
    padding: 0.3rem 0.5rem;
    border-bottom: 1px solid var(--border);
  }
  .place-name {
    font-size: 0.8rem;
    font-weight: 600;
  }
  .place-buttons {
    display: flex;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .place-buttons button {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.2rem 0.55rem;
    font-size: 0.8rem;
  }
  .accept:not(:disabled) {
    color: #16a34a;
    border-color: #16a34a;
  }
  .reject:not(:disabled) {
    color: #dc2626;
    border-color: #dc2626;
  }
  .runs {
    padding: 0.4rem 0.5rem;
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
  :global(.dark) del,
  :global(.dark) .reject:not(:disabled) {
    color: #f87171;
  }
  :global(.dark) ins,
  :global(.dark) .accept:not(:disabled) {
    color: #4ade80;
  }
  .use {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 0.6rem;
    flex-wrap: wrap;
  }
  .hint {
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
</style>
