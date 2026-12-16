<script lang="ts">
  /**
   * Choose the value of a `ref` or `page` cell (spec `database-editing`, "Ref
   * and page cells"): a search field over the rows of the referenced table or
   * the pages of the vault, and "None" to clear. Arrow keys move, Enter
   * chooses, Escape cancels.
   */
  import { onMount } from 'svelte';

  let {
    value,
    options,
    label,
    autofocus = true,
    onPick,
    onCancel,
  }: {
    value: string;
    options: { value: string; label: string }[];
    /** Accessible name of the search field. */
    label: string;
    autofocus?: boolean;
    onPick: (value: string) => void;
    onCancel: () => void;
  } = $props();

  let query = $state('');
  let inputEl = $state<HTMLInputElement | null>(null);
  const NONE = { value: '', label: 'None' };
  const shown = $derived([
    NONE,
    ...options.filter((o) => o.label.toLowerCase().includes(query.trim().toLowerCase())),
  ]);
  // svelte-ignore state_referenced_locally
  let highlighted = $state(Math.max(0, [NONE, ...options].findIndex((o) => o.value === value)));

  $effect(() => {
    void query;
    highlighted = Math.min(highlighted, shown.length - 1);
  });

  function onKeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      highlighted = Math.min(shown.length - 1, highlighted + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      highlighted = Math.max(0, highlighted - 1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const o = shown[highlighted];
      if (o) onPick(o.value);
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
</style>
