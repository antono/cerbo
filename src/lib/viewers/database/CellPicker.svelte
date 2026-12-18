<script lang="ts">
  /**
   * Choose the value of a `ref`, `page`, `enum` or `file` cell (spec
   * `database-editing`, "Ref and page cells", "Enum cells and options",
   * "Multiple values"): a search over the column's choices; in a `multiple`
   * column the chosen values show as chips that can be added, removed and
   * reordered, and Done keeps them. A `page` column with a `class` lists the
   * pages of that class and offers "Create «title» as <class>"; a `file`
   * column offers to add a file as a new attachment.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { open } from '@tauri-apps/plugin-dialog';
  import { ChevronLeft, ChevronRight, Plus, X } from 'lucide-svelte';
  import { loadPages, loadVaultObjects } from '../../stores.svelte';
  import type { DatabaseColumn } from './database';
  import RefPicker from './RefPicker.svelte';
  import { contextOf, joinValues, moved, pickerOptions, type CellEnv, type PickerExtra } from './pickers';
  import { cellValues, cellView } from './types';

  let {
    column,
    env,
    value,
    onPick,
    onCancel,
    onCreated,
  }: {
    column: DatabaseColumn;
    env: CellEnv;
    /** The cell as stored. */
    value: string;
    /** Keep `value` (one value, or the lines of a `multiple` cell). */
    onPick: (value: string) => void;
    onCancel: () => void;
    /** A page of the column's class was made: the lists of that class are stale. */
    onCreated?: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let values = $state(cellValues(column, value));
  // svelte-ignore state_referenced_locally
  let adding = $state(column.multiple === true && values.length === 0);
  let error = $state('');
  let doneEl = $state<HTMLButtonElement | null>(null);

  const options = $derived(pickerOptions(column, env));
  const available = $derived(options.filter((o) => !values.includes(o.value)));
  const info = $derived(column.type === 'page' && column.class ? env.classPages[column.class] : undefined);
  const note = $derived(info && !info.filtered ? info.note : undefined);

  function text(v: string): string {
    return cellView({ ...column, multiple: false }, v, env.data, env.pages, contextOf(env)).text || v;
  }

  function choose(v: string) {
    error = '';
    if (!column.multiple) {
      onPick(v);
      return;
    }
    if (v !== '' && !values.includes(v)) values = [...values, v];
    adding = false;
    queueMicrotask(() => doneEl?.focus());
  }

  async function guarded(run: () => Promise<string | null>) {
    error = '';
    try {
      const picked = await run();
      if (picked !== null) choose(picked);
    } catch (e) {
      error = String(e);
    }
  }

  async function createPage(title: string): Promise<string | null> {
    const uuid = await invoke<string>('page_create_of_class', { title, class: column.class });
    await loadPages();
    onCreated?.();
    return `cerbo:///${uuid}`;
  }

  async function addFile(): Promise<string | null> {
    const path = await open({ multiple: false, directory: false });
    if (typeof path !== 'string') return null;
    const uuid = await invoke<string>('attachment_add', { uuid: env.dbUuid, srcPath: path });
    await loadVaultObjects();
    return `cerbo:///${uuid}`;
  }

  function extras(query: string): PickerExtra[] {
    const title = query.trim();
    if (column.type === 'page' && column.class) {
      if (title === '' || options.some((o) => o.label.toLowerCase() === title.toLowerCase())) return [];
      return [{ key: 'create', label: `Create «${title}» as ${column.class}`, run: () => guarded(() => createPage(title)) }];
    }
    if (column.type === 'file') return [{ key: 'add-file', label: 'Add a file…', run: () => guarded(addFile) }];
    return [];
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.defaultPrevented) {
      e.preventDefault();
      e.stopPropagation();
      onCancel();
    }
  }

  onMount(() => {
    if (column.multiple && !adding) doneEl?.focus();
  });
</script>

{#if column.multiple}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="multi" role="group" aria-label={column.name} data-testid="multi-picker" onkeydown={onKeydown} tabindex="-1">
    {#if values.length}
      <ul class="chips">
        {#each values as v, i (v)}
          <li class="chip" data-testid="multi-chip" data-value={v}>
            <span class="chip-text">{text(v)}</span>
            <button type="button" aria-label="Move {text(v)} earlier" disabled={i === 0} onclick={() => (values = moved(values, i, -1))}>
              <ChevronLeft size={12} />
            </button>
            <button
              type="button"
              aria-label="Move {text(v)} later"
              disabled={i === values.length - 1}
              onclick={() => (values = moved(values, i, 1))}
            >
              <ChevronRight size={12} />
            </button>
            <button type="button" aria-label="Remove {text(v)}" data-testid="multi-chip-remove" onclick={() => (values = values.filter((x) => x !== v))}>
              <X size={12} />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if adding}
      <RefPicker
        value=""
        options={available}
        label={column.name}
        allowNone={false}
        {note}
        {extras}
        onPick={choose}
        onCancel={() => {
          adding = false;
          if (values.length === 0) onCancel();
          else queueMicrotask(() => doneEl?.focus());
        }}
      />
    {:else}
      <div class="actions">
        <button type="button" class="add" data-testid="multi-add" onclick={() => (adding = true)}><Plus size={14} /> Add</button>
        <button type="button" class="done" data-testid="multi-done" bind:this={doneEl} onclick={() => onPick(joinValues(values))}>Done</button>
      </div>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </div>
{:else}
  <RefPicker {value} {options} label={column.name} {note} {extras} {onPick} {onCancel} />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
{/if}

<style>
  .multi {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 14rem;
    max-width: 100%;
    padding: 0.4rem;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.15);
    outline: none;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.1rem;
    padding: 0.1rem 0.2rem 0.1rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--sidebar-bg);
    font-size: 0.8rem;
  }
  .chip button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 20px;
    min-height: 20px;
    padding: 0;
    border: none;
    border-radius: 999px;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .chip button:hover:not(:disabled) {
    background: var(--accent, var(--border));
    color: var(--fg);
  }
  .chip button:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .actions {
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .add,
  .done {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    min-height: 32px;
    padding: 0.2rem 0.7rem;
    border-radius: var(--radius);
    font: inherit;
    font-size: 0.85rem;
    cursor: pointer;
  }
  .add {
    border: 1px dashed var(--border);
    background: none;
    color: var(--muted-foreground);
  }
  .done {
    border: none;
    background: var(--primary);
    color: var(--primary-foreground);
  }
  .error {
    margin: 0;
    color: #ef4444;
    font-size: 0.8rem;
  }
</style>
