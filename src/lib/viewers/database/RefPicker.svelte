<script lang="ts">
  /**
   * Choose the value of a `ref`, `page`, `enum` or `file` cell (spec
   * `database-editing`, "Ref and page cells"): a search field over the rows,
   * pages, options or attachments, "None" to clear, and the extra rows the
   * caller offers for what was typed ("Create «title» as <class>", "Add a
   * file…"). Arrow keys move, Enter chooses, Escape cancels.
   */
  import { onMount } from 'svelte';
  import type { PickerExtra } from './pickers';

  let {
    value,
    options,
    label,
    autofocus = true,
    allowNone = true,
    note,
    extras,
    onPick,
    onCancel,
  }: {
    value: string;
    options: { value: string; label: string }[];
    /** Accessible name of the search field. */
    label: string;
    autofocus?: boolean;
    /** Offer "None" to clear the value. */
    allowNone?: boolean;
    /** Said above the list, e.g. why it is not narrowed. */
    note?: string;
    /** Extra rows for the text typed so far. */
    extras?: (query: string) => PickerExtra[];
    onPick: (value: string) => void;
    onCancel: () => void;
  } = $props();

  let query = $state('');
  let inputEl = $state<HTMLInputElement | null>(null);
  const NONE = { value: '', label: 'None' };
  const shown = $derived([
    ...(allowNone ? [NONE] : []),
    ...options.filter((o) => o.label.toLowerCase().includes(query.trim().toLowerCase())),
  ]);
  const more = $derived(extras?.(query) ?? []);
  // svelte-ignore state_referenced_locally
  let highlighted = $state(Math.max(0, [...(allowNone ? [NONE] : []), ...options].findIndex((o) => o.value === value)));

  $effect(() => {
    void query;
    highlighted = Math.min(highlighted, shown.length + more.length - 1);
  });

  function choose(i: number) {
    if (i < shown.length) onPick(shown[i].value);
    else void more[i - shown.length]?.run();
  }

  function onKeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      highlighted = Math.min(shown.length + more.length - 1, highlighted + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      highlighted = Math.max(0, highlighted - 1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      choose(highlighted);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      onCancel();
    }
  }

  onMount(() => {
    if (autofocus) inputEl?.focus();
  });
</script>

<div class="picker" data-testid="ref-picker">
  <input
    class="search"
    bind:this={inputEl}
    bind:value={query}
    onkeydown={onKeydown}
    placeholder="Search…"
    aria-label={label}
    data-testid="ref-picker-search"
    autocomplete="off"
    spellcheck="false"
  />
  {#if note}<p class="note" data-testid="ref-picker-note">{note}</p>{/if}
  <ul role="listbox" aria-label={label}>
    {#each shown as o, i (o.value)}
      <li>
        <button
          type="button"
          role="option"
          aria-selected={o.value === value}
          class:highlighted={i === highlighted}
          class:none={o.value === ''}
          data-testid="ref-picker-option"
          data-value={o.value}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => onPick(o.value)}
        >
          {o.label}
        </button>
      </li>
    {/each}
    {#each more as x, j (x.key)}
      <li>
        <button
          type="button"
          class="extra"
          class:highlighted={shown.length + j === highlighted}
          data-testid="ref-picker-extra"
          data-extra={x.key}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => void x.run()}
        >
          {x.label}
        </button>
      </li>
    {/each}
  </ul>
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    min-width: 12rem;
    max-width: 100%;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.15);
  }
  .search {
    border: none;
    border-bottom: 1px solid var(--border);
    background: transparent;
    color: var(--fg);
    font: inherit;
    padding: 0.4rem 0.5rem;
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0.25rem;
    max-height: 14rem;
    overflow-y: auto;
  }
  button {
    display: block;
    width: 100%;
    min-height: 32px;
    padding: 0.3rem 0.5rem;
    border: none;
    border-radius: calc(var(--radius) - 2px);
    background: none;
    color: var(--fg);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button.highlighted,
  button:hover {
    background: var(--accent, var(--sidebar-bg));
  }
  button[aria-selected='true'] {
    font-weight: 600;
  }
  button.none {
    color: var(--muted-foreground);
  }
  button.extra {
    color: var(--primary);
  }
  .note {
    margin: 0;
    padding: 0.3rem 0.5rem;
    font-size: 0.75rem;
    color: var(--muted-foreground);
    border-bottom: 1px solid var(--border);
  }
</style>
