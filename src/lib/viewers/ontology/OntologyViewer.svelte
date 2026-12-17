<script lang="ts">
  /**
   * Viewer of an `Ontology` object (spec `ontology-viewer`): its vocabulary
   * in two views, Tree (the class hierarchy with search, and the properties)
   * and Schema (a node-link diagram), sharing one selection whose card shows
   * beside the view. On a phone-sized window the card of the Tree view fills
   * the screen with Back, and the Schema view shows it as a sheet. A
   * vocabulary the vault owns offers Add type.
   */
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { ArrowLeft, BookA, ChevronDown, ChevronRight, ListTree, Network, Plus, Search, X } from 'lucide-svelte';
  import { app } from '../../stores.svelte';
  import type { ViewerProps } from '../registry';
  import ViewerHeader from '../ViewerHeader.svelte';
  import AddTypeDialog from './AddTypeDialog.svelte';
  import OntologyCard from './OntologyCard.svelte';
  import SchemaView from './SchemaView.svelte';
  import {
    buildTree,
    busiestClass,
    cardOf,
    filterTree,
    initialExpanded,
    LARGE_VOCABULARY,
    matches,
    namer,
    revealKeys,
    schemaOf,
    visibleRows,
    type OntologyData,
    type Usage,
  } from './ontology';

  let { object }: ViewerProps = $props();

  let data = $state<OntologyData | null>(null);
  let usage = $state<Usage>({});
  let loadError = $state<string | null>(null);
  let view = $state<'tree' | 'schema'>('tree');
  let selected = $state<string | null>(null);
  let query = $state('');
  let expanded = $state(new Set<string>());
  let showAll = $state(false);
  /** On a phone: whether the card covers the view. */
  let cardOpen = $state(false);
  let adding = $state(false);
  let propertiesOpen = $state(true);

  const narrow = $derived(app.widthClass === 'narrow');
  const roots = $derived(data ? buildTree(data) : []);
  const shownRoots = $derived(filterTree(roots, query));
  const rows = $derived(visibleRows(shownRoots, expanded, query.trim() !== ''));
  const properties = $derived(data ? data.properties.filter((p) => matches(p, query)) : []);
  const card = $derived(data && selected ? cardOf(data, selected, usage) : null);
  const schema = $derived(data && view === 'schema' ? schemaOf(data, selected, showAll) : null);
  const large = $derived((data?.classes.length ?? 0) > LARGE_VOCABULARY);
  const classRefs = $derived(data ? data.classes.map((c) => namer(data!)(c.iri)) : []);

  async function load(uuid: string) {
    try {
      const d = await invoke<OntologyData>('ontology_read', { uuid });
      if (object.uuid !== uuid) return;
      const first = data === null;
      data = d;
      loadError = null;
      if (first) expanded = initialExpanded(buildTree(d), d.classes.length);
      if (selected && !cardOf(d, selected)) selected = null;
    } catch (e) {
      if (object.uuid === uuid) loadError = String(e);
      return;
    }
    try {
      const u = await invoke<Usage>('ontology_usage', { uuid });
      if (object.uuid === uuid) usage = u;
    } catch {
      // Usage is extra: without the index the card shows no pages.
    }
  }

  $effect(() => {
    const uuid = object.uuid;
    untrack(() => {
      data = null;
      usage = {};
      loadError = null;
      selected = null;
      query = '';
      cardOpen = false;
      showAll = false;
      view = 'tree';
    });
    void load(uuid);
  });

  // The vault's objects changed (a sync, the agent, a new type): read again.
  let seenObjects: unknown = untrack(() => app.vaultObjects);
  $effect(() => {
    const objects = app.vaultObjects;
    const changed = objects !== seenObjects;
    seenObjects = objects;
    untrack(() => {
      if (changed && data !== null && !adding) void load(object.uuid);
    });
  });

  // A large schema starts somewhere: the selected class, or the busiest one.
  $effect(() => {
    if (view !== 'schema' || !data || selected || !large) return;
    untrack(() => (selected = busiestClass(data!)));
  });

  function select(iri: string) {
    selected = iri;
    cardOpen = true;
    if (data && view === 'tree') {
      const keys = revealKeys(roots, iri);
      if (keys.some((k) => !expanded.has(k))) expanded = new Set([...expanded, ...keys]);
    }
  }

  function toggle(key: string) {
    const next = new Set(expanded);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    expanded = next;
  }

  function setView(next: 'tree' | 'schema') {
    view = next;
    if (narrow && next === 'tree') cardOpen = false;
  }

  async function addType(type: { name: string; label: string; comment: string; parent: string | null }) {
    const iri = await invoke<string>('ontology_add_type', {
      uuid: object.uuid,
      name: type.name,
      label: type.label || null,
      comment: type.comment || null,
      parent: type.parent,
    });
    await load(object.uuid);
    select(iri);
  }

  const parentForNew = $derived(selected && data?.classes.some((c) => c.iri === selected) ? selected : null);
</script>

<div class="ontology-viewer" data-testid="ontology-viewer" data-view={view}>
  <ViewerHeader {object} title={data?.title ?? object.title} icon={BookA}>
    <div class="switch" role="group" aria-label="View">
      <button
        class="action"
        class:active={view === 'tree'}
        data-testid="ontology-view-tree"
        aria-pressed={view === 'tree'}
        title="Tree"
        onclick={() => setView('tree')}
      >
        <ListTree size={16} />{#if !narrow}<span>Tree</span>{/if}
      </button>
      <button
        class="action"
        class:active={view === 'schema'}
        data-testid="ontology-view-schema"
        aria-pressed={view === 'schema'}
        title="Schema"
        onclick={() => setView('schema')}
      >
        <Network size={16} />{#if !narrow}<span>Schema</span>{/if}
      </button>
    </div>
    {#if data?.vaultOwned}
      <button class="action" data-testid="ontology-add-type" title="Add type" aria-label="Add type" onclick={() => (adding = true)}>
        <Plus size={16} />{#if !narrow}<span>Add type</span>{/if}
      </button>
    {/if}
  </ViewerHeader>

  {#if loadError}
    <div class="message" role="alert">{loadError}</div>
  {:else if !data}
    <div class="message">Loading…</div>
  {:else}
    <div class="meta" data-testid="ontology-meta">
      {#if data.prefix}<span class="prefix" data-testid="ontology-prefix">{data.prefix}:</span>{/if}
      {#if data.namespace}<code class="namespace" title={data.namespace}>{data.namespace}</code>{/if}
      <span class="counts">{data.classes.length} classes · {data.properties.length} properties</span>
      {#if data.source}<span class="source" title={data.source}>from {data.source}</span>{/if}
    </div>
    {#if data.description}
      <p class="description" data-testid="ontology-description">{data.description}</p>
    {/if}
    {#if data.warning}
      <div class="message warning" role="alert" data-testid="ontology-warning">This ontology has no readable vocabulary. {data.warning}</div>
    {/if}

    <div class="body" class:narrow>
      <div class="main" class:hidden={narrow && view === 'tree' && cardOpen && card}>
        {#if view === 'tree'}
          <div class="search">
            <Search size={14} />
            <input
              data-testid="ontology-search"
              aria-label="Search classes and properties"
              placeholder="Search classes and properties"
              bind:value={query}
              spellcheck="false"
            />
            {#if query}
              <button class="clear" aria-label="Clear search" onclick={() => (query = '')}><X size={14} /></button>
            {/if}
          </div>
          <div class="tree" data-testid="ontology-tree">
            <div class="section-title">Classes</div>
            {#if rows.length === 0}
              <p class="none">{query ? 'No class matches.' : 'No classes.'}</p>
            {/if}
            {#each rows as row (row.node.key)}
              <div
                class="row"
                class:selected={!row.node.external && row.node.iri === selected}
                class:external={row.node.external}
                style:padding-left="{0.5 + row.depth * 1.1}rem"
                data-testid="ontology-class-row"
                data-iri={row.node.iri}
                data-depth={row.depth}
              >
                {#if row.node.children.length > 0}
                  <button
                    class="twisty"
                    aria-label={row.open ? 'Collapse' : 'Expand'}
                    aria-expanded={row.open}
                    data-testid="ontology-twisty"
                    onclick={() => toggle(row.node.key)}
                  >
                    {#if row.open}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}
                  </button>
                {:else}
                  <span class="twisty-space"></span>
                {/if}
                <button class="row-main" onclick={() => select(row.node.iri)}>
                  <span class="row-name">{row.node.name}</span>
                  {#if row.node.label && row.node.label !== row.node.name.split(':').pop()}
                    <span class="row-label">{row.node.label}</span>
                  {/if}
                  {#if (usage[row.node.iri]?.length ?? 0) > 0}
                    <span class="count" data-testid="ontology-usage-count" title="Pages annotated with it">{usage[row.node.iri].length}</span>
                  {/if}
                </button>
              </div>
            {/each}
            {#if data.properties.length > 0}
              <button class="section-title toggle" aria-expanded={propertiesOpen} onclick={() => (propertiesOpen = !propertiesOpen)}>
                {#if propertiesOpen}<ChevronDown size={12} />{:else}<ChevronRight size={12} />{/if}
                Properties ({properties.length})
              </button>
              {#if propertiesOpen}
                {#each properties as prop (prop.iri)}
                  <div class="row" class:selected={prop.iri === selected} data-testid="ontology-property-row" data-iri={prop.iri}>
                    <span class="twisty-space"></span>
                    <button class="row-main" onclick={() => select(prop.iri)}>
                      <span class="row-name">{prop.name}</span>
                      {#if prop.label && prop.label !== prop.name.split(':').pop()}<span class="row-label">{prop.label}</span>{/if}
                    </button>
                  </div>
                {/each}
              {/if}
            {/if}
          </div>
        {:else if schema}
          <div class="schema-wrap">
            {#if large}
              <div class="scope">
                <button class="action" data-testid="ontology-schema-scope" onclick={() => (showAll = !showAll)}>
                  {showAll ? 'Show neighbourhood' : `Show all ${data.classes.length} classes`}
                </button>
              </div>
            {/if}
            <SchemaView {schema} {selected} onSelect={select} />
          </div>
        {/if}
      </div>

      {#if card && (!narrow || (view === 'tree' && cardOpen))}
        <aside class="card-pane" class:full={narrow} data-testid="ontology-card-pane">
          {#if narrow}
            <button class="back" data-testid="ontology-card-back" onclick={() => (cardOpen = false)}>
              <ArrowLeft size={16} /> Back
            </button>
          {/if}
          <OntologyCard {card} onSelect={select} />
        </aside>
      {:else if !narrow}
        <aside class="card-pane empty">
          <p class="none">Select a class or property to see it here.</p>
        </aside>
      {/if}

      {#if narrow && view === 'schema' && card && cardOpen}
        <div class="sheet" data-testid="ontology-card-sheet">
          <button class="sheet-close" aria-label="Close" data-testid="ontology-card-close" onclick={() => (cardOpen = false)}><X size={16} /></button>
          <OntologyCard {card} onSelect={select} />
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if adding && data}
  <AddTypeDialog classes={classRefs} parent={parentForNew} onSave={addType} onClose={() => (adding = false)} />
{/if}

<style>
  .ontology-viewer {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }
  .switch {
    display: inline-flex;
    gap: 0.25rem;
  }
  .switch :global(.action.active) {
    background: var(--accent);
    border-color: var(--primary);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.25rem 0.75rem;
    padding: 0 1.25rem 0.5rem;
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
  .prefix {
    font-family: ui-monospace, monospace;
    font-weight: 600;
    color: var(--fg);
  }
  .namespace,
  .source {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  .description {
    margin: 0 1.25rem 0.5rem;
    font-size: 0.85rem;
    max-height: 4.5em;
    overflow: auto;
  }
  .message {
    padding: 1rem 1.25rem;
    color: var(--muted-foreground);
  }
  .message.warning {
    color: #b45309;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    border-top: 1px solid var(--border);
    position: relative;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .main.hidden {
    display: none;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0.5rem 0.75rem;
    padding: 0 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--muted-foreground);
  }
  .search input {
    flex: 1;
    min-width: 0;
    padding: 0.4rem 0;
    border: none;
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: 0.9rem;
    outline: none;
  }
  .clear {
    display: inline-flex;
    border: none;
    background: none;
    color: inherit;
    cursor: pointer;
  }
  .tree {
    flex: 1;
    overflow: auto;
    padding-bottom: 1rem;
  }
  .section-title {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.5rem 0.75rem 0.25rem;
    font-size: 0.7rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted-foreground);
  }
  .section-title.toggle {
    width: 100%;
    border: none;
    background: none;
    cursor: pointer;
    text-align: left;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.15rem;
    padding-right: 0.5rem;
  }
  .row.selected {
    background: var(--accent);
  }
  .row.external .row-name {
    color: var(--muted-foreground);
    font-style: italic;
  }
  .twisty,
  .twisty-space {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 26px;
    flex-shrink: 0;
  }
  .twisty {
    border: none;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
    padding: 0;
  }
  .row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    min-height: 28px;
    padding: 0.15rem 0.25rem;
    border: none;
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: 0.9rem;
    text-align: left;
    cursor: pointer;
  }
  .row:not(.selected) .row-main:hover {
    background: var(--accent-hover);
  }
  .row-name {
    white-space: nowrap;
  }
  .row-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted-foreground);
    font-size: 0.8rem;
  }
  .count {
    margin-left: auto;
    padding: 0 0.4rem;
    border-radius: 999px;
    background: var(--accent);
    color: var(--muted-foreground);
    font-size: 0.75rem;
  }
  .none {
    margin: 0.5rem 0.75rem;
    font-size: 0.85rem;
    color: var(--muted-foreground);
  }
  .card-pane {
    width: 340px;
    flex-shrink: 0;
    border-left: 1px solid var(--border);
    overflow: auto;
  }
  .card-pane.full {
    width: 100%;
    border-left: none;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    margin: 0.5rem 0.75rem 0;
    min-height: var(--tap-target);
    padding: 0 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    cursor: pointer;
  }
  .schema-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .scope {
    position: absolute;
    top: 0.5rem;
    left: 0.5rem;
    z-index: 2;
  }
  .scope :global(.action),
  .scope .action {
    min-height: 32px;
    padding: 0 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: 0.8rem;
    cursor: pointer;
  }
  .sheet {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    max-height: 60%;
    overflow: auto;
    z-index: 3;
    background: var(--bg);
    border-top: 1px solid var(--border);
    box-shadow: 0 -8px 24px rgba(0, 0, 0, 0.15);
  }
  .sheet-close {
    position: absolute;
    top: 0.4rem;
    right: 0.4rem;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--tap-target);
    height: var(--tap-target);
    border: none;
    background: none;
    color: var(--fg);
    cursor: pointer;
  }
  @media (pointer: coarse) {
    .row-main {
      min-height: var(--tap-target);
    }
    .twisty,
    .twisty-space {
      width: 32px;
      height: var(--tap-target);
    }
  }
</style>
