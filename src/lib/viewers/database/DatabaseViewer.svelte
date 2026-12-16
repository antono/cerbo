<script lang="ts">
  /**
   * Viewer and editor of a `Database` object (spec `database-editing`): one
   * tab per table, its rows in a grid. On the desktop a cell is edited in
   * place (keys as in a spreadsheet); on a phone-sized window a tap on a row
   * opens the row form. Tables and columns have menus; every change goes to
   * core as one edit (`database_edit`), which applies it to the files as they
   * are now and returns the database.
   */
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import {
    Columns3,
    Database as DatabaseIcon,
    Ellipsis,
    Pencil,
    Plus,
    Rows3,
    Table2,
    Trash2,
    Type,
  } from 'lucide-svelte';
  import { app, openCerboObject } from '../../stores.svelte';
  import RowMenu, { type RowMenuItem } from '../../RowMenu.svelte';
  import ConfirmationDialog from '../../ConfirmationDialog.svelte';
  import RenameObjectDialog from '../../RenameObjectDialog.svelte';
  import type { ViewerProps } from '../registry';
  import ViewerHeader from '../ViewerHeader.svelte';
  import ColumnDialog from './ColumnDialog.svelte';
  import RefPicker from './RefPicker.svelte';
  import RowFormDialog from './RowFormDialog.svelte';
  import type { DatabaseData, DatabaseEdit, EditResult } from './database';
  import { cellEdit, formEdit, gridKey, needsIds, nextCell, reloadOnObjects, rowIsGone, rowOf, toggled, type Cell } from './grid';
  import { cellNote, cellView, COLUMN_TYPE_LABELS, pageOptions, refOptions, refusal, type ColumnType } from './types';

  let { object }: ViewerProps = $props();

  let data = $state<DatabaseData | null>(null);
  let loadError = $state<string | null>(null);
  let selected = $state(0);
  /** The selected cell of the grid. */
  let sel = $state<Cell | null>(null);
  /** The cell being edited and its value so far. */
  let editing = $state<{ row: number; col: number; value: string } | null>(null);
  /** Why the last change was refused, shown under the grid. */
  let message = $state<string | null>(null);
  let menu = $state<{ x: number; y: number; items: RowMenuItem[]; label: string } | null>(null);
  type Dialog =
    | { kind: 'renameTable'; table: string }
    | { kind: 'addColumn' }
    | { kind: 'renameColumn'; column: string }
    | { kind: 'retype'; column: string; type: string; ref?: string }
    | { kind: 'confirm'; title: string; message: string; confirmLabel: string; run: () => Promise<void> }
    | { kind: 'form'; row: number | null };
  let dialog = $state<Dialog | null>(null);
  let gridEl = $state<HTMLTableElement | null>(null);

  const narrow = $derived(app.widthClass === 'narrow');
  const table = $derived(data?.tables[selected] ?? null);
  const pages = $derived(app.pages.map((p) => ({ uuid: p.uuid, title: p.title })));

  async function load(uuid: string) {
    try {
      const d = await invoke<DatabaseData>('database_read', { uuid });
      if (object.uuid !== uuid) return;
      data = d;
      loadError = null;
      selected = Math.min(selected, Math.max(0, d.tables.length - 1));
    } catch (e) {
      if (object.uuid === uuid) loadError = String(e);
    }
  }

  $effect(() => {
    const uuid = object.uuid;
    untrack(() => {
      data = null;
      loadError = null;
      selected = 0;
      sel = null;
      editing = null;
      message = null;
    });
    void load(uuid);
  });

  // The vault's objects changed (a sync, the agent, a rename): read the
  // database again, unless a cell is being edited (spec D7).
  let seenObjects: unknown = untrack(() => app.vaultObjects);
  $effect(() => {
    const objects = app.vaultObjects;
    const changed = objects !== seenObjects;
    seenObjects = objects;
    untrack(() => {
      if (reloadOnObjects(changed, data !== null, editing !== null)) void load(object.uuid);
    });
  });

  /** Send one edit to core; on refusal show why (and reload when the row is gone). */
  async function apply(edit: DatabaseEdit): Promise<EditResult | null> {
    try {
      const result = await invoke<EditResult>('database_edit', { uuid: object.uuid, edit });
      data = result.database;
      message = null;
      return result;
    } catch (e) {
      message = String(e);
      if (rowIsGone(message)) {
        editing = null;
        await load(object.uuid);
      }
      return null;
    }
  }

  /** A hand-written table gets its ids before its first row edit. */
  async function withIds(): Promise<boolean> {
    if (!table || !needsIds(table)) return true;
    return (await apply({ kind: 'assignIds', table: table.name })) !== null;
  }

  function selectTable(i: number) {
    if (i === selected) return;
    selected = i;
    sel = null;
    editing = null;
    message = null;
  }

  // ── Cells ────────────────────────────────────────────────────────────────

  function focusGrid() {
    queueMicrotask(() => gridEl?.focus());
  }

  function startEditing(cell: Cell, initial?: string) {
    if (!table || narrow) return;
    const c = table.columns[cell.col];
    sel = cell;
    if (c.type === 'bool') {
      void toggle(cell);
      return;
    }
    message = null;
    editing = { row: cell.row, col: cell.col, value: initial ?? table.rows[cell.row][cell.col] };
  }

  /** Save the edited cell; false (still editing) when it was refused. */
  async function saveCell(value: string): Promise<boolean> {
    const e = editing;
    if (!e || !table || !data) return true;
    const column = table.columns[e.col];
    if (value === table.rows[e.row]?.[e.col]) {
      editing = null;
      return true;
    }
    const why = refusal(column, value, data, pages);
    if (why) {
      message = why;
      editing = { ...e, value };
      return false;
    }
    if (!(await withIds()) || !table) return false;
    const done = await apply(cellEdit(table, e.row, e.col, value));
    if (!done) {
      if (editing) editing = { ...e, value };
      return false;
    }
    editing = null;
    return true;
  }

  async function toggle(cell: Cell) {
    if (!table) return;
    const value = toggled(table.rows[cell.row][cell.col]);
    if (!(await withIds()) || !table) return;
    await apply(cellEdit(table, cell.row, cell.col, value));
  }

  async function onEditorKey(e: KeyboardEvent) {
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter' || e.key === 'Tab') {
      e.preventDefault();
      e.stopPropagation();
      const at = editing && { row: editing.row, col: editing.col };
      if (!(await saveCell(input.value)) || !at || !table) return;
      sel = e.key === 'Tab' ? (nextCell(at, table.rows.length, table.columns.length, e.shiftKey) ?? at) : at;
      focusGrid();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editing = null;
      message = null;
      focusGrid();
    } else {
      e.stopPropagation();
    }
  }

  function onEditorBlur(e: FocusEvent) {
    if (editing) void saveCell((e.currentTarget as HTMLInputElement).value);
  }

  async function pick(value: string) {
    if (await saveCell(value)) focusGrid();
  }

  function onGridKey(e: KeyboardEvent) {
    if (editing || !table || table.columns.length === 0 || table.rows.length === 0) return;
    const at = sel ?? { row: 0, col: 0 };
    const action = gridKey(
      { key: e.key, shift: e.shiftKey, ctrl: e.ctrlKey, meta: e.metaKey, alt: e.altKey },
      at,
      table.rows.length,
      table.columns.length,
      table.columns[at.col].type,
    );
    if (action.kind === 'none') return;
    e.preventDefault();
    e.stopPropagation();
    if (action.kind === 'move') sel = action.to;
    else if (action.kind === 'edit') startEditing(at, action.initial);
    else void toggle(at);
  }

  function onCellClick(cell: Cell) {
    if (!table) return;
    if (narrow) {
      dialog = { kind: 'form', row: cell.row };
      return;
    }
    if (editing && (editing.row !== cell.row || editing.col !== cell.col)) return;
    sel = cell;
    if (table.columns[cell.col].type === 'bool') void toggle(cell);
    focusGrid();
  }

  function focusEditor(node: HTMLInputElement) {
    node.focus();
    node.setSelectionRange(node.value.length, node.value.length);
  }

  // ── Rows ─────────────────────────────────────────────────────────────────

  async function addRow() {
    if (!table) return;
    if (narrow) {
      dialog = { kind: 'form', row: null };
      return;
    }
    if (!(await withIds()) || !table) return;
    const name = table.name;
    const result = await apply({ kind: 'addRow', table: name });
    if (!result?.rowId || !data) return;
    const row = rowOf(data, name, result.rowId);
    if (row >= 0 && table && table.columns.length > 0) startEditing({ row, col: 0 });
  }

  function confirmDeleteRow(row: number) {
    if (!table) return;
    const t = table.name;
    const id = table.ids[row];
    const label = table.rows[row].find((v) => v !== '') ?? 'this row';
    dialog = {
      kind: 'confirm',
      title: 'Delete row?',
      message: `"${label}" is removed from table ${t}.`,
      confirmLabel: 'Delete',
      run: async () => {
        if (!(await withIds()) || !table) return;
        // A hand-written table got its ids just now: take the row's new id.
        await apply({ kind: 'deleteRow', table: t, id: id || table.ids[row] });
        sel = null;
      },
    };
  }

  async function saveForm(row: number | null, values: string[]) {
    if (!table) return;
    if (!(await withIds()) || !table) throw new Error(message ?? 'the table cannot be edited');
    const edit = formEdit(table, row, values);
    if (!edit) return;
    if (!(await apply(edit))) throw new Error(message ?? 'not saved');
  }

  function rowMenu(e: MouseEvent, row: number) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = {
      x: r.left,
      y: r.bottom,
      label: 'Row',
      items: [
        { id: 'row.edit', label: 'Edit row', icon: Pencil, onSelect: () => (dialog = { kind: 'form', row }) },
        { id: 'row.delete', label: 'Delete row', icon: Trash2, danger: true, onSelect: () => confirmDeleteRow(row) },
      ],
    };
  }

  // ── Tables and columns ───────────────────────────────────────────────────

  async function addTable() {
    const result = await apply({ kind: 'addTable' });
    if (result?.table && data) selectTable(data.tables.findIndex((t) => t.name === result.table));
  }

  function tableMenu(e: MouseEvent, name: string) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = {
      x: r.left,
      y: r.bottom,
      label: 'Table',
      items: [
        { id: 'table.rename', label: 'Rename table', icon: Pencil, onSelect: () => (dialog = { kind: 'renameTable', table: name }) },
        {
          id: 'table.delete',
          label: 'Delete table',
          icon: Trash2,
          danger: true,
          onSelect: () =>
            (dialog = {
              kind: 'confirm',
              title: 'Delete table?',
              message: `Table ${name} and all its rows are deleted.`,
              confirmLabel: 'Delete',
              run: async () => {
                if (await apply({ kind: 'deleteTable', table: name })) selected = 0;
              },
            }),
        },
      ],
    };
  }

  function columnMenu(e: MouseEvent, column: string) {
    if (!table) return;
    const c = table.columns.find((x) => x.name === column)!;
    const t = table.name;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = {
      x: r.left,
      y: r.bottom,
      label: 'Column',
      items: [
        { id: 'column.rename', label: 'Rename column', icon: Pencil, onSelect: () => (dialog = { kind: 'renameColumn', column }) },
        {
          id: 'column.type',
          label: 'Change type',
          icon: Type,
          onSelect: () => (dialog = { kind: 'retype', column, type: c.type, ref: c.ref }),
        },
        {
          id: 'column.delete',
          label: 'Delete column',
          icon: Trash2,
          danger: true,
          onSelect: () =>
            (dialog = {
              kind: 'confirm',
              title: 'Delete column?',
              message: `Column ${column} and its values in every row of ${t} are deleted.`,
              confirmLabel: 'Delete',
              run: async () => {
                await apply({ kind: 'deleteColumn', table: t, column });
              },
            }),
        },
      ],
    };
  }

  /** Run an edit from a dialog: throws core's refusal so the dialog shows it. */
  async function fromDialog(edit: DatabaseEdit) {
    const result = await apply(edit);
    if (!result) {
      const why = message;
      message = null;
      throw new Error(why ?? 'refused');
    }
  }

  function typeLabel(type: string, ref?: string): string {
    return type === 'ref' && ref ? `→ ${ref}` : (COLUMN_TYPE_LABELS[type as ColumnType] ?? type);
  }
</script>

<div class="db-viewer" data-testid="database-viewer">
  <ViewerHeader {object} title={data?.title ?? object.title} icon={DatabaseIcon} />

  {#if loadError}
    <p class="message error" role="alert">{loadError}</p>
  {:else if !data}
    <p class="message">Loading…</p>
  {:else}
    <div class="tabs" role="tablist" aria-label="Tables">
      {#each data.tables as t, i (t.name)}
        <div class="tab" class:active={i === selected}>
          <button
            role="tab"
            aria-selected={i === selected}
            data-testid="database-table-tab"
            onclick={() => selectTable(i)}
          >
            {t.name}
            <span class="count">{t.rows.length}</span>
          </button>
          {#if i === selected}
            <button
              class="icon-btn"
              data-testid="database-table-menu"
              aria-label="Table {t.name} actions"
              title="Table actions"
              onclick={(e) => tableMenu(e, t.name)}
            >
              <Ellipsis size={14} />
            </button>
          {/if}
        </div>
      {/each}
      <button class="icon-btn add-tab" data-testid="database-add-table" aria-label="Add table" title="Add table" onclick={addTable}>
        <Plus size={16} />
      </button>
    </div>

    {#if data.tables.length === 0}
      <p class="message">This database has no tables.</p>
    {:else if table}
      <div class="grid-wrap" data-testid="database-grid-wrap">
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <table
          data-testid="database-table"
          role="grid"
          aria-label="Table {table.name}"
          tabindex="0"
          bind:this={gridEl}
          onkeydown={onGridKey}
        >
          <thead>
            <tr>
              <th class="handle" aria-label="Row"></th>
              {#each table.columns as c (c.name)}
                <th data-column={c.name}>
                  <div class="th">
                    <span class="col-text">
                      <span class="col-name">{c.name}</span>
                      <span class="col-type">{typeLabel(c.type, c.ref)}</span>
                    </span>
                    <button
                      class="icon-btn"
                      data-testid="database-column-menu"
                      aria-label="Column {c.name} actions"
                      title="Column actions"
                      onclick={(e) => columnMenu(e, c.name)}
                    >
                      <Ellipsis size={14} />
                    </button>
                  </div>
                </th>
              {/each}
              <th class="add-col">
                <button
                  class="icon-btn"
                  data-testid="database-add-column"
                  aria-label="Add column"
                  title="Add column"
                  onclick={() => (dialog = { kind: 'addColumn' })}
                >
                  <Plus size={16} />
                </button>
              </th>
            </tr>
          </thead>
          <tbody>
            {#each table.rows as row, r (table.ids[r] || r)}
              <tr data-row-id={table.ids[r]}>
                <td class="handle">
                  <button
                    class="icon-btn"
                    data-testid="database-row-menu"
                    aria-label="Row {r + 1} actions"
                    title="Row actions"
                    onclick={(e) => rowMenu(e, r)}
                  >
                    <Ellipsis size={14} />
                  </button>
                </td>
                {#each table.columns as c, i (c.name)}
                  {@const view = cellView(c, row[i] ?? '', data, pages)}
                  {@const note = cellNote(c, view)}
                  {@const isSel = sel?.row === r && sel?.col === i}
                  {@const isEdit = editing?.row === r && editing?.col === i}
                  <td
                    role="gridcell"
                    class:num={c.type === 'number'}
                    class:selected={isSel}
                    class:invalid={view.invalid}
                    class:missing={view.missing}
                    class:editing={isEdit}
                    aria-selected={isSel}
                    aria-invalid={view.invalid || undefined}
                    title={note ?? undefined}
                    data-column={c.name}
                    data-value={row[i] ?? ''}
                    onclick={() => onCellClick({ row: r, col: i })}
                    ondblclick={() => startEditing({ row: r, col: i })}
                  >
                    {#if isEdit && editing && (c.type === 'ref' || c.type === 'page')}
                      <div class="picker-wrap">
                        <RefPicker
                          value={editing.value}
                          options={c.type === 'ref' ? refOptions(data, c.ref) : pageOptions(pages)}
                          label={c.name}
                          onPick={pick}
                          onCancel={() => {
                            editing = null;
                            focusGrid();
                          }}
                        />
                      </div>
                    {:else if isEdit && editing}
                      <input
                        class="cell-input"
                        data-testid="database-cell-input"
                        aria-label={c.name}
                        aria-invalid={message !== null}
                        inputmode={c.type === 'number' ? 'decimal' : undefined}
                        placeholder={c.type === 'date' ? 'YYYY-MM-DD' : ''}
                        value={editing.value}
                        use:focusEditor
                        onkeydown={onEditorKey}
                        onblur={onEditorBlur}
                      />
                    {:else if c.type === 'bool'}
                      <span class="bool" aria-label={row[i] === 'true' ? 'yes' : 'no'}>{row[i] === 'true' ? '✓' : ''}</span>
                    {:else if view.page}
                      {@const target = view.page}
                      <button
                        class="link"
                        onclick={(e) => {
                          e.stopPropagation();
                          void openCerboObject(target);
                        }}>{view.text}</button
                      >
                    {:else}
                      {view.text}
                    {/if}
                    {#if note && !isEdit}<span class="sr-only">({note})</span>{/if}
                  </td>
                {/each}
                <td class="add-col"></td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if table.columns.length === 0}
          <p class="message">This table has no columns.</p>
        {:else if table.rows.length === 0}
          <p class="message">No rows.</p>
        {/if}
        <button class="add-row" data-testid="database-add-row" onclick={addRow}>
          <Plus size={16} /> Add row
        </button>
      </div>
    {/if}
    {#if message}
      <p class="message error" role="alert" data-testid="database-message">{message}</p>
    {/if}
  {/if}
</div>

{#if menu}
  <RowMenu x={menu.x} y={menu.y} items={menu.items} label={menu.label} onClose={() => (menu = null)} />
{/if}

{#if dialog?.kind === 'renameTable'}
  {@const name = dialog.table}
  <RenameObjectDialog
    current={name}
    heading="Rename table"
    icon={Table2}
    testid="rename-table"
    onRename={async (title) => {
      await fromDialog({ kind: 'renameTable', table: name, name: title });
    }}
    onClose={() => (dialog = null)}
  />
{:else if dialog?.kind === 'renameColumn' && table}
  {@const column = dialog.column}
  {@const t = table.name}
  <RenameObjectDialog
    current={column}
    heading="Rename column"
    icon={Columns3}
    testid="rename-column"
    onRename={async (title) => {
      await fromDialog({ kind: 'renameColumn', table: t, column, name: title });
    }}
    onClose={() => (dialog = null)}
  />
{:else if dialog?.kind === 'addColumn' && table && data}
  {@const t = table.name}
  <ColumnDialog
    heading="Add column"
    testid="add-column"
    name=""
    tables={data.tables.map((x) => x.name)}
    confirmLabel="Add"
    onSave={async (c) => {
      await fromDialog({ kind: 'addColumn', table: t, name: c.name, type: c.type, ref: c.ref });
    }}
    onClose={() => (dialog = null)}
  />
{:else if dialog?.kind === 'retype' && table && data}
  {@const d = dialog}
  {@const t = table.name}
  <ColumnDialog
    heading="Change type of {d.column}"
    testid="retype-column"
    type={d.type}
    ref={d.ref}
    tables={data.tables.map((x) => x.name)}
    confirmLabel="Change"
    onSave={async (c) => {
      await fromDialog({ kind: 'setColumnType', table: t, column: d.column, type: c.type, ref: c.ref });
    }}
    onClose={() => (dialog = null)}
  />
{:else if dialog?.kind === 'confirm'}
  {@const d = dialog}
  <ConfirmationDialog
    title={d.title}
    message={d.message}
    confirmLabel={d.confirmLabel}
    onClose={() => (dialog = null)}
    onConfirm={async () => {
      // `d` is read again on use, and is gone once the dialog closes.
      const run = d.run;
      dialog = null;
      await run();
    }}
  />
{:else if dialog?.kind === 'form' && table && data}
  {@const row = dialog.row}
  <RowFormDialog
    {data}
    {table}
    {row}
    {pages}
    onSave={(values) => saveForm(row, values)}
    onDelete={() => {
      if (row !== null) confirmDeleteRow(row);
    }}
    onClose={() => {
      if (dialog?.kind === 'form') dialog = null;
    }}
  />
{/if}

<style>
  .db-viewer {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--editor-bg);
    color: var(--fg);
  }

  .tabs {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0 1.25rem;
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    flex-shrink: 0;
  }

  .tab {
    display: inline-flex;
    align-items: center;
    border-bottom: 2px solid transparent;
  }

  .tab.active {
    border-bottom-color: var(--primary);
  }

  .tab button[role='tab'] {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.5rem 0.5rem 0.5rem 0.75rem;
    border: none;
    background: none;
    color: var(--muted-foreground);
    font: inherit;
    cursor: pointer;
    white-space: nowrap;
  }

  .tab.active button[role='tab'] {
    color: var(--fg);
  }

  .count {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 28px;
    min-height: 28px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
    flex-shrink: 0;
  }

  .icon-btn:hover {
    background: var(--accent, var(--sidebar-bg));
    color: var(--fg);
  }

  .grid-wrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 1.25rem 1.25rem;
  }

  table {
    border-collapse: collapse;
    font-size: 0.875rem;
    min-width: 100%;
    outline: none;
  }

  th,
  td {
    border: 1px solid var(--border);
    padding: 0.35rem 0.6rem;
    text-align: left;
    vertical-align: top;
    white-space: pre-wrap;
  }

  th {
    position: sticky;
    top: 0;
    background: var(--sidebar-bg);
    font-weight: 600;
    z-index: 1;
  }

  .th {
    display: flex;
    align-items: flex-start;
    gap: 0.25rem;
  }

  .col-text {
    flex: 1;
    min-width: 0;
  }

  .col-type {
    display: block;
    font-size: 0.7rem;
    font-weight: 400;
    color: var(--muted-foreground);
  }

  .handle,
  .add-col {
    width: 1%;
    padding: 0.15rem;
    text-align: center;
    border-left-color: transparent;
    border-right-color: transparent;
  }

  td {
    cursor: default;
  }

  td.num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  table:focus td.selected,
  td.selected {
    outline: 2px solid var(--primary);
    outline-offset: -2px;
  }

  td.invalid {
    background: color-mix(in srgb, #ef4444 12%, transparent);
  }

  td.missing {
    color: var(--muted-foreground);
    font-style: italic;
  }

  td.editing {
    padding: 0;
    position: relative;
  }

  .cell-input {
    width: 100%;
    min-width: 6rem;
    box-sizing: border-box;
    padding: 0.35rem 0.6rem;
    border: none;
    outline: 2px solid var(--primary);
    outline-offset: -2px;
    background: var(--bg);
    color: var(--fg);
    font: inherit;
  }

  .picker-wrap {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 5;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }

  .bool {
    display: inline-block;
    min-width: 1rem;
    text-align: center;
  }

  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--primary);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .add-row {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    margin-top: 0.5rem;
    min-height: 36px;
    padding: 0.3rem 0.75rem;
    border: 1px dashed var(--border);
    border-radius: var(--radius);
    background: none;
    color: var(--muted-foreground);
    font: inherit;
    cursor: pointer;
  }

  .add-row:hover {
    color: var(--fg);
  }

  .message {
    padding: 1rem 1.25rem;
    color: var(--muted-foreground);
  }

  .message.error {
    color: var(--destructive, #dc2626);
  }
</style>
