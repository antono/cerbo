<script lang="ts">
  /**
   * Read-only viewer of a `Database` object: one tab per table, its rows in a
   * plain table. A `page` cell holding a `cerbo:` link opens that object.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { Database as DatabaseIcon } from 'lucide-svelte';
  import { openCerboObject } from '../../stores.svelte';
  import type { ViewerProps } from '../registry';
  import ViewerHeader from '../ViewerHeader.svelte';
  import { cerboUuid, type DatabaseData } from './database';

  let { object }: ViewerProps = $props();

  let data = $state<DatabaseData | null>(null);
  let error = $state<string | null>(null);
  let selected = $state(0);

  $effect(() => {
    const uuid = object.uuid;
    data = null;
    error = null;
    selected = 0;
    invoke<DatabaseData>('database_read', { uuid })
      .then((d) => {
        if (object.uuid === uuid) data = d;
      })
      .catch((e) => {
        if (object.uuid === uuid) error = String(e);
      });
  });

  let table = $derived(data?.tables[selected] ?? null);
</script>

<div class="db-viewer" data-testid="database-viewer">
  <ViewerHeader {object} title={data?.title ?? object.title} icon={DatabaseIcon} />

  {#if error}
    <p class="message error" role="alert">{error}</p>
  {:else if !data}
    <p class="message">Loading…</p>
  {:else if data.tables.length === 0}
    <p class="message">This database has no tables.</p>
  {:else}
    <div class="tabs" role="tablist">
      {#each data.tables as t, i (t.name)}
        <button
          role="tab"
          aria-selected={i === selected}
          class:active={i === selected}
          data-testid="database-table-tab"
          onclick={() => (selected = i)}
        >
          {t.name}
          <span class="count">{t.rows.length}</span>
        </button>
      {/each}
    </div>

    {#if table}
      <div class="grid-wrap">
        {#if table.columns.length === 0}
          <p class="message">This table has no columns.</p>
        {:else}
          <table data-testid="database-table">
            <thead>
              <tr>
                {#each table.columns as c (c.name)}
                  <th>
                    <span class="col-name">{c.name}</span>
                    <span class="col-type">{c.ref ? `→ ${c.ref}` : c.type}</span>
                  </th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each table.rows as row, r (r)}
                <tr>
                  {#each table.columns as c, i (c.name)}
                    {@const cell = row[i] ?? ''}
                    {@const target = c.type === 'page' ? cerboUuid(cell) : null}
                    <td class:num={c.type === 'number'}>
                      {#if target}
                        <button class="link" onclick={() => openCerboObject(target)}>{cell}</button>
                      {:else}
                        {cell}
                      {/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
          {#if table.rows.length === 0}
            <p class="message">No rows.</p>
          {/if}
        {/if}
      </div>
    {/if}
  {/if}
</div>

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
    gap: 0.25rem;
    padding: 0 1.25rem;
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    flex-shrink: 0;
  }

  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.5rem 0.75rem;
    border: none;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--muted-foreground);
    font: inherit;
    cursor: pointer;
    white-space: nowrap;
  }

  .tabs button.active {
    color: var(--fg);
    border-bottom-color: var(--primary);
  }

  .count {
    font-size: 0.75rem;
    color: var(--muted-foreground);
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
  }

  .col-type {
    display: block;
    font-size: 0.7rem;
    font-weight: 400;
    color: var(--muted-foreground);
  }

  td.num {
    text-align: right;
    font-variant-numeric: tabular-nums;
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

  .message {
    padding: 1rem 1.25rem;
    color: var(--muted-foreground);
  }

  .message.error {
    color: var(--destructive, #dc2626);
  }
</style>
