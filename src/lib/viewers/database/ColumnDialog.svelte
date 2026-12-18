<script lang="ts">
  /**
   * Add a column or change a column (spec `database-editing`, "Columns",
   * "Changing a column type", "Enum cells and options", "Number units",
   * "Column meaning in the column dialog"): a name (when adding), a type and,
   * as the type asks, the table a `ref` column points to, whether a cell holds
   * several values, a unit, and the options of a choice with their order. A
   * collapsed "Meaning" section holds the column's property and class, the
   * unit's IRI and the options' IRIs. Core checks the rest; its refusal is
   * shown here and the dialog stays open.
   */
  import { onMount } from 'svelte';
  import { ArrowDown, ArrowUp, ChevronRight, Columns3, Plus, Trash2 } from 'lucide-svelte';
  import OptionSelect from '#lib/components/OptionSelect.svelte';
  import { Input } from '#lib/components/ui/input/index.js';
  import { Switch } from '#lib/components/ui/switch/index.js';
  import * as Collapsible from '#lib/components/ui/collapsible/index.js';
  import TermPicker from './TermPicker.svelte';
  import { draftOf, draftOptions, optionProblem, optionRows, type ColumnDraft, type OptionRow } from './column-draft';
  import type { DatabaseColumn } from './database';
  import { CLASS_TYPES, COLUMN_TYPE_LABELS, COLUMN_TYPES, MULTIPLE_TYPES } from './types';
  import { loadVocabulary, type Vocabulary } from './vocabulary';

  let {
    heading,
    testid,
    name: initialName = null,
    column = undefined,
    warnings = [],
    tables,
    confirmLabel,
    onSave,
    onClose,
  }: {
    heading: string;
    /** Prefix of test ids: `<testid>-dialog`, `-name`, `-type`, `-ref`, `-multiple`, `-unit`, `-confirm`, … */
    testid: string;
    /** The column name field's start value; null leaves the field out (change a column). */
    name?: string | null;
    /** The column being changed; absent for a new one. */
    column?: DatabaseColumn;
    /** What does not resolve in the column's semantic names (`warningsFor`). */
    warnings?: string[];
    /** Tables a `ref` column can point to. */
    tables: string[];
    confirmLabel: string;
    /** Save; throws to show why it was refused. */
    onSave: (draft: ColumnDraft) => Promise<void>;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  const start = draftOf(column ?? { name: initialName ?? '' });
  // svelte-ignore state_referenced_locally
  let name = $state(initialName ?? '');
  let type = $state(start.type);
  // svelte-ignore state_referenced_locally
  let ref = $state(start.ref ?? tables[0] ?? '');
  let multiple = $state(start.multiple);
  let unit = $state(start.unit);
  let unitIri = $state(start.unitIri);
  let property = $state(start.property);
  let cls = $state(start.class);
  // svelte-ignore state_referenced_locally
  let rows = $state<OptionRow[]>(optionRows(column?.options));
  // svelte-ignore state_referenced_locally
  let nextKey = rows.length;
  // A name that does not resolve is shown, so the section starts open.
  // svelte-ignore state_referenced_locally
  let meaningOpen = $state(warnings.length > 0);
  let vocabulary = $state<Vocabulary | null>(null);
  let saving = $state(false);
  let error = $state('');
  let nameEl = $state<HTMLInputElement | null>(null);

  const withName = $derived(initialName !== null);
  const canMultiple = $derived(MULTIPLE_TYPES.includes(type));
  const hasClass = $derived(CLASS_TYPES.includes(type));
  const optionIssue = $derived(type === 'enum' ? optionProblem(rows) : null);
  const validation = $derived(
    withName && name.trim() === ''
      ? 'name must not be empty'
      : withName && name.trim() === 'id'
        ? '"id" is reserved for the row ids'
        : type === 'ref' && !ref
          ? 'choose the table it points to'
          : optionIssue,
  );

  // The vocabulary is read when Meaning is first opened.
  $effect(() => {
    if (meaningOpen && vocabulary === null) void loadVocabulary().then((v) => (vocabulary = v));
  });

  function addOption() {
    rows.push({ key: nextKey++, orig: null, value: '', iri: '' });
    queueMicrotask(() => {
      const inputs = document.querySelectorAll<HTMLInputElement>(`[data-testid="${testid}-option-value"]`);
      inputs[inputs.length - 1]?.focus();
    });
  }

  function moveOption(i: number, by: number) {
    const j = i + by;
    if (j < 0 || j >= rows.length) return;
    [rows[i], rows[j]] = [rows[j], rows[i]];
  }

  async function save(e?: Event) {
    e?.preventDefault();
    if (saving || validation !== null) return;
    saving = true;
    error = '';
    try {
      await onSave({
        name: name.trim(),
        type,
        ref: type === 'ref' ? ref : undefined,
        multiple: canMultiple && multiple,
        unit: type === 'number' ? unit.trim() : '',
        unitIri: type === 'number' ? unitIri.trim() : '',
        property: property.trim(),
        class: hasClass ? cls.trim() : '',
        ...(type === 'enum' ? draftOptions(rows) : { options: [], renames: [] }),
      });
      onClose();
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.defaultPrevented) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }

  onMount(() => nameEl?.focus());
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div
    class="dialog-modal"
    data-testid="{testid}-dialog"
    onclick={(e) => e.stopPropagation()}
    onkeydown={onKeydown}
    role="dialog"
    aria-modal="true"
    aria-label={heading}
    tabindex="-1"
  >
    <div class="header">
      <Columns3 size={18} />
      <span class="title">{heading}</span>
    </div>

    <form class="body" onsubmit={save}>
      {#if withName}
        <div class="field">
          <label for="{testid}-name" class="field-label">Name</label>
          <input
            id="{testid}-name"
            data-testid="{testid}-name"
            class="dialog-input"
            class:invalid={validation !== null && name !== ''}
            bind:this={nameEl}
            bind:value={name}
            spellcheck="false"
            autocomplete="off"
            disabled={saving}
          />
        </div>
      {/if}
      <div class="field">
        <span class="field-label">Type</span>
        <OptionSelect
          value={type}
          options={COLUMN_TYPES.map((t) => ({ value: t, label: COLUMN_TYPE_LABELS[t] }))}
          onChange={(v) => (type = v)}
          label="Column type"
          testid="{testid}-type"
        />
      </div>
      {#if type === 'ref'}
        <div class="field">
          <span class="field-label">Points to table</span>
          <OptionSelect
            value={ref || null}
            options={tables.map((t) => ({ value: t, label: t }))}
            onChange={(v) => (ref = v)}
            label="Table it points to"
            testid="{testid}-ref"
          />
        </div>
      {/if}
      {#if canMultiple}
        <div class="field row">
          <label class="field-label" for="{testid}-multiple">Several values</label>
          <Switch id="{testid}-multiple" data-testid="{testid}-multiple" bind:checked={multiple} aria-label="Several values" />
        </div>
      {/if}
      {#if type === 'number'}
        <div class="field">
          <label class="field-label" for="{testid}-unit">Unit</label>
          <Input id="{testid}-unit" data-testid="{testid}-unit" bind:value={unit} placeholder="GiB, EUR…" autocomplete="off" spellcheck={false} />
        </div>
      {/if}
      {#if type === 'enum'}
        <div class="field">
          <span class="field-label">Options</span>
          <ul class="options" data-testid="{testid}-options">
            {#each rows as r, i (r.key)}
              <li class="option">
                <div class="option-line">
                  <Input
                    data-testid="{testid}-option-value"
                    aria-label="Option {i + 1}"
                    bind:value={r.value}
                    autocomplete="off"
                    spellcheck={false}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        e.stopPropagation();
                        addOption();
                      }
                    }}
                  />
                  <button type="button" class="icon" aria-label="Move option {i + 1} up" data-testid="{testid}-option-up" disabled={i === 0} onclick={() => moveOption(i, -1)}>
                    <ArrowUp size={14} />
                  </button>
                  <button
                    type="button"
                    class="icon"
                    aria-label="Move option {i + 1} down"
                    data-testid="{testid}-option-down"
                    disabled={i === rows.length - 1}
                    onclick={() => moveOption(i, 1)}
                  >
                    <ArrowDown size={14} />
                  </button>
                  <button type="button" class="icon" aria-label="Remove option {i + 1}" data-testid="{testid}-option-remove" onclick={() => rows.splice(i, 1)}>
                    <Trash2 size={14} />
                  </button>
                </div>
                {#if meaningOpen}
                  <Input
                    data-testid="{testid}-option-iri"
                    aria-label="IRI of option {i + 1}"
                    placeholder="IRI of the individual, e.g. hw:RTX4090"
                    bind:value={r.iri}
                    autocomplete="off"
                    spellcheck={false}
                  />
                {/if}
              </li>
            {/each}
          </ul>
          <button type="button" class="add-option" data-testid="{testid}-option-add" onclick={addOption}><Plus size={14} /> Add option</button>
        </div>
      {/if}

      {#if warnings.length > 0}
        <ul class="warnings" data-testid="{testid}-warnings">
          {#each warnings as w (w)}
            <li class="warning-msg">{w}</li>
          {/each}
        </ul>
      {/if}

      <Collapsible.Root bind:open={meaningOpen} class="meaning">
        <Collapsible.Trigger class="meaning-toggle" data-testid="{testid}-meaning">
          <ChevronRight size={14} class={meaningOpen ? 'turned' : ''} />
          <span class="field-label">Meaning</span>
        </Collapsible.Trigger>
        <Collapsible.Content>
          <div class="meaning-body" data-testid="{testid}-meaning-body">
            <div class="field">
              <span class="field-label">Property</span>
              <TermPicker
                value={property}
                options={vocabulary?.properties ?? []}
                loading={vocabulary === null}
                onChange={(v) => (property = v)}
                label="Property"
                testid="{testid}-property"
              />
            </div>
            {#if hasClass}
              <div class="field">
                <span class="field-label">Class of the values</span>
                <TermPicker
                  value={cls}
                  options={vocabulary?.classes ?? []}
                  loading={vocabulary === null}
                  onChange={(v) => (cls = v)}
                  label="Class"
                  testid="{testid}-class"
                />
              </div>
            {/if}
            {#if type === 'number'}
              <div class="field">
                <label class="field-label" for="{testid}-unit-iri">Unit IRI</label>
                <Input
                  id="{testid}-unit-iri"
                  data-testid="{testid}-unit-iri"
                  bind:value={unitIri}
                  placeholder="e.g. qudt:GigaBYTE"
                  autocomplete="off"
                  spellcheck={false}
                />
              </div>
            {/if}
            {#if type === 'enum'}
              <p class="hint">An option's IRI is set in its row above.</p>
            {/if}
          </div>
        </Collapsible.Content>
      </Collapsible.Root>

      {#if validation && (name !== '' || !withName)}
        <div class="error-msg">{validation}</div>
      {/if}
      {#if error}
        <div class="error-msg" role="alert">{error}</div>
      {/if}
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      <button type="button" class="ghost-btn" data-testid="{testid}-cancel" onclick={onClose}>Cancel</button>
      <button
        type="button"
        class="primary-btn"
        data-testid="{testid}-confirm"
        onclick={() => save()}
        disabled={saving || validation !== null}
      >
        {confirmLabel}
      </button>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 15vh 0.75rem 0.75rem;
    z-index: 1000;
    overflow-y: auto;
  }
  /* On a phone the dialog starts at the top and its footer sticks to the bottom of the screen. */
  @media (max-width: 640px) {
    .modal-backdrop {
      padding-top: 0.75rem;
    }
  }
  .dialog-modal {
    width: 100%;
    max-width: 460px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    margin: auto 0;
  }
  .header {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--sidebar-bg);
    border-radius: var(--radius-lg, 12px) var(--radius-lg, 12px) 0 0;
  }
  .title {
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .body {
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
  }
  .dialog-input {
    background: transparent;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0.6rem 0.8rem;
    font-size: 1rem;
    color: var(--fg);
    outline: none;
  }
  .dialog-input:focus {
    border-color: var(--primary);
  }
  .dialog-input.invalid {
    border-color: #ef4444;
  }
  .error-msg {
    color: #ef4444;
    font-size: 0.85rem;
  }
  .dialog-footer {
    position: sticky;
    bottom: 0;
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    background: var(--sidebar-bg);
    border-top: 1px solid var(--border);
    border-radius: 0 0 var(--radius-lg, 12px) var(--radius-lg, 12px);
  }
  .primary-btn,
  .ghost-btn {
    border-radius: var(--radius);
    padding: 0.4rem 0.9rem;
    font-size: 0.85rem;
    font-weight: 500;
    cursor: pointer;
  }
  .primary-btn {
    background: var(--primary);
    color: var(--primary-foreground);
    border: none;
  }
  .primary-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .ghost-btn {
    background: none;
    color: var(--fg);
    border: 1px solid var(--border);
  }
  .field.row {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }
  .options {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .option {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .option-line {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  .icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 32px;
    min-height: 32px;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
    flex-shrink: 0;
  }
  .icon:hover:not(:disabled) {
    background: var(--accent, var(--sidebar-bg));
    color: var(--fg);
  }
  .icon:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .add-option {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    min-height: 32px;
    padding: 0.2rem 0.7rem;
    border: 1px dashed var(--border);
    border-radius: var(--radius);
    background: none;
    color: var(--muted-foreground);
    font: inherit;
    font-size: 0.85rem;
    cursor: pointer;
  }
  :global(.meaning-toggle) {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    min-height: 32px;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
  }
  :global(.meaning-toggle .turned) {
    transform: rotate(90deg);
  }
  .meaning-body {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding-top: 0.5rem;
  }
  .warnings {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .warning-msg {
    color: var(--warning, #b45309);
    font-size: 0.85rem;
  }
  .hint {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
</style>
