<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { Search, FileText, File, Command } from 'lucide-svelte';
  import { app, openPage, openCerboObject, canOpenObject, createPage, closeAllDialogs } from './stores.svelte';
  import { searchHits, type SearchHit } from './search-results';
  import { kindForObjectType } from './object-kinds/registry';
  import { objectTypeLabel } from './object-label';
  import { isModKey, isMac } from './hotkeys';
  import { actionForKey, actionIcon, actionLabel, hotkeyText, type Action } from './actions';
  import { appActions } from './action-host';
  import { commandResults, isCommandQuery, runCommand, withSearchMode } from './command-mode';

  let { onClose }: { onClose: () => void } = $props();

  // `Ctrl+Shift+P` opens search with `>` already typed (spec `command-palette`).
  let query = $state(app.searchPrefill);

  // Search opened again while it is showing: closing and reopening in one
  // tick keeps this component mounted (e.g. "Search pages" run from command
  // mode), so take the new prefill here instead of at mount.
  const opensAtMount = app.searchOpens;
  $effect(() => {
    if (app.searchOpens === opensAtMount) return;
    query = untrack(() => app.searchPrefill);
    void tick().then(() => {
      inputEl?.focus();
      inputEl?.setSelectionRange(query.length, query.length);
    });
  });
  const commandMode = $derived(isCommandQuery(query));
  let selectedIndex = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);

  let listEl = $state<HTMLUListElement | null>(null);

  // Reset selection when query changes
  $effect(() => {
    query;
    selectedIndex = 0;
  });

  // Keep the selected entry visible: the command list is longer than the box.
  $effect(() => {
    const i = selectedIndex;
    listEl?.querySelectorAll<HTMLElement>('.result-item')[i]?.scrollIntoView?.({ block: 'nearest' });
  });

  async function handleCreate() {
    const title = query.trim();
    if (!title) return;

    try {
      const existing = app.pages.find(p => p.title.toLowerCase() === title.toLowerCase());
      if (existing) {
        openPage(existing.uuid);
      } else {
        await createPage(title);
      }
      onClose();
    } catch (e) {
      console.error('Failed to create/open page:', e);
    }
  }

  /** The Pages / Commands switch: change mode, keep what was typed. */
  function setMode(commands: boolean) {
    query = withSearchMode(query, commands);
    void tick().then(() => {
      inputEl?.focus();
      inputEl?.setSelectionRange(query.length, query.length);
    });
  }

  /** Close search, then run the action, exactly as its button or hotkey would. */
  function runAction(action: Action) {
    runCommand(action, appActions, closeAllDialogs);
  }

  onMount(() => {
    inputEl?.focus();
    // Put the caret after a prefilled `>`.
    inputEl?.setSelectionRange(query.length, query.length);

    async function handleWindowKeydown(e: KeyboardEvent) {
      // Hotkeys that work over dialogs (a second `Ctrl+Shift+P` closes search)
      // go on to the global handler.
      if (actionForKey(e, { dialogOpen: true, inputFocused: true, editorTab: app.editorTab })) return;

      // Prevent leak to editor
      e.stopPropagation();

      if (commandMode) {
        const list = commands;
        if (e.key === 'ArrowDown') {
          e.preventDefault();
          selectedIndex = (selectedIndex + 1) % (list.length || 1);
        } else if (e.key === 'ArrowUp') {
          e.preventDefault();
          selectedIndex = (selectedIndex - 1 + (list.length || 1)) % (list.length || 1);
        } else if (e.key === 'Enter') {
          e.preventDefault();
          if (list[selectedIndex]) runAction(list[selectedIndex]);
        } else if (e.key === 'Escape') {
          e.preventDefault();
          onClose();
        }
        return;
      }

      const list = results();

      // Ctrl/Cmd + Enter always tries to create/open exact match
      if (isModKey(e, 'Enter')) {
        e.preventDefault();
        await handleCreate();
        return;
      }

      if (e.key === 'ArrowDown') {
        e.preventDefault();
        selectedIndex = (selectedIndex + 1) % (list.length || 1);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        selectedIndex = (selectedIndex - 1 + (list.length || 1)) % (list.length || 1);
      } else if (e.key === 'Enter') {
        e.preventDefault();
        if (list[selectedIndex]) {
          openHit(list[selectedIndex]);
        } else if (query.trim()) {
          // No results selected, create new page
          await handleCreate();
        }
      } else if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      }
    }

    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });

  // Every object type by title (spec `object-search`): pages first, then
  // databases, files, views and the rest.
  const results = $derived(() =>
    searchHits(query, { pages: app.pages, objects: app.vaultObjects, views: app.views, openable: canOpenObject }),
  );

  /** Open a hit the way a `cerbo:` link to it opens: a page in the editor, a database in its viewer, … */
  function openHit(hit: SearchHit) {
    onClose();
    if (hit.objectType === 'Product') openPage(hit.uuid);
    else void openCerboObject(hit.uuid);
  }

  /** The hit's icon: its kind's (page, database, view), else a file. */
  function hitIcon(hit: SearchHit) {
    return kindForObjectType(hit.objectType)?.icon ?? (hit.objectType === 'Product' ? FileText : File);
  }

  /** Under a hit that is not a page: what it is ("Database", "Image", …). */
  function hitType(hit: SearchHit): string | null {
    if (hit.objectType === 'Product') return null;
    const object = app.vaultObjects.find((o) => o.uuid === hit.uuid);
    return objectTypeLabel(object ?? { uuid: hit.uuid, title: hit.title, objectType: hit.objectType });
  }

  // Command mode: registry actions that apply now and match the text after `>`.
  const commands = $derived(commandMode ? commandResults(query, appActions) : []);
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div 
    class="search-modal" 
    onclick={(e) => e.stopPropagation()} 
    role="dialog" 
    aria-modal="true"
    tabindex="-1"
  >

    <div class="search-input-wrap">
      <Search size={18} class="search-icon" />
      <input
        bind:this={inputEl}
        bind:value={query}
        placeholder={commandMode ? 'Run a command...' : 'Search pages, databases, files...'}
        aria-label={commandMode ? 'Search commands' : 'Search objects'}
        class="search-input"
        spellcheck="false"
        autocomplete="off"
      />
    </div>

    <!-- Pages / Commands without typing `>` (spec `command-palette`, touch screens). -->
    <div class="search-modes" role="group" aria-label="Search for">
      <button
        class="search-mode"
        aria-pressed={!commandMode}
        data-testid="search-mode-pages"
        onclick={() => setMode(false)}
      >
        <FileText size={14} />Objects
      </button>
      <button
        class="search-mode"
        aria-pressed={commandMode}
        data-testid="search-mode-commands"
        onclick={() => setMode(true)}
      >
        <Command size={14} />Commands
      </button>
    </div>

    {#if commandMode}
    <ul class="results commands" bind:this={listEl}>
      {#each commands as action, i (action.id)}
        {@const Icon = actionIcon(action, appActions)}
        <li>
          <button
            class="result-item command-item"
            class:selected={i === selectedIndex}
            data-action={action.id}
            onclick={() => runAction(action)}
          >
            <Icon size={16} class="result-icon" />
            <span class="result-title">{actionLabel(action, appActions)}</span>
            {#if action.hotkey}
              <kbd class="result-hotkey">{hotkeyText(action.hotkey)}</kbd>
            {/if}
          </button>
        </li>
      {/each}
      {#if commands.length === 0}
        <li class="no-results">
          <p>No commands match "{query.slice(1).trim()}"</p>
        </li>
      {/if}
    </ul>
    {:else}
    <ul class="results" bind:this={listEl}>
      {#each results() as hit, i (hit.uuid)}
        {@const Icon = hitIcon(hit)}
        {@const type = hitType(hit)}
        <li>
          <button
            class="result-item"
            class:selected={i === selectedIndex}
            data-uuid={hit.uuid}
            data-object-type={hit.objectType}
            onclick={() => openHit(hit)}
          >
            <Icon size={16} class="result-icon" />
            <span class="result-title">{hit.title}</span>
            {#if type}
              <span class="result-type" data-testid="search-result-type">{type}</span>
            {/if}
          </button>
        </li>
      {/each}
      {#if results().length === 0}
        <li class="no-results">
          <p>Nothing found matching "{query}"</p>
          {#if query.trim()}
            <button class="create-page-btn" onclick={handleCreate}>
              <FileText size={16} />
              Create page "{query}"
            </button>
          {/if}
        </li>
      {/if}
    </ul>
    {/if}

    <div class="search-footer">
      <span><kbd>↑↓</kbd> to navigate</span>
      {#if commandMode}
        <span><kbd>↵</kbd> to run</span>
      {:else}
        <span><kbd>↵</kbd> to open</span>
        <span><kbd>{isMac ? '⌘' : 'Ctrl'} + ↵</kbd> to create</span>
        <span><kbd>&gt;</kbd> for commands</span>
      {/if}
      <span><kbd>esc</kbd> to close</span>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    backdrop-filter: blur(2px);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 20vh;
    z-index: 1000;
  }

  .search-modal {
    width: 100%;
    max-width: 600px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .search-input-wrap {
    display: flex;
    align-items: center;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    gap: 0.75rem;
  }

  .search-modes {
    display: flex;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
  }

  .search-mode {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    /* A finger-sized target on touch screens. */
    min-height: 2.25rem;
    padding: 0 0.9rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: transparent;
    color: var(--muted-foreground);
    font-size: 0.85rem;
    cursor: pointer;
  }

  .search-mode[aria-pressed='true'] {
    background: var(--accent, var(--sidebar-bg));
    color: var(--fg);
    border-color: var(--primary);
  }

  .search-icon {
    color: var(--muted-foreground);
  }

  .search-input {
    flex: 1;
    background: transparent;
    border: none;
    font-size: 1.1rem;
    color: var(--fg);
    outline: none;
  }

  .results {
    list-style: none;
    padding: 0.5rem;
    margin: 0;
    max-height: 50vh;
    overflow-y: auto;
  }

  .result-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.6rem 0.75rem;
    border: none;
    background: transparent;
    border-radius: var(--radius);
    cursor: pointer;
    text-align: left;
    color: var(--fg);
    transition: all 0.1s;
  }

  .result-item.selected {
    background: var(--primary);
    color: #fff;
  }

  .result-item.selected .result-icon {
    color: rgba(255, 255, 255, 0.8);
  }

  .result-icon {
    color: var(--muted-foreground);
    flex-shrink: 0;
  }

  .result-title {
    font-weight: 500;
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .result-type {
    flex-shrink: 0;
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }

  .result-hotkey {
    flex-shrink: 0;
    color: var(--muted-foreground);
  }

  .result-item.selected .result-hotkey {
    color: var(--fg);
  }

  .no-results {
    padding: 2rem;
    text-align: center;
    color: var(--muted-foreground);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1rem;
  }

  .no-results p {
    margin: 0;
  }

  .create-page-btn {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    background: var(--primary);
    color: white;
    border: none;
    padding: 0.5rem 1rem;
    border-radius: var(--radius);
    font-weight: 500;
    cursor: pointer;
    transition: opacity 0.2s;
  }

  .create-page-btn:hover {
    opacity: 0.9;
  }

  .search-footer {
    display: flex;
    gap: 1.5rem;
    padding: 0.5rem 1rem;
    background: var(--sidebar-bg);
    border-top: 1px solid var(--border);
    font-size: 0.7rem;
    color: var(--muted-foreground);
  }

  kbd {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 4px;
    font-family: inherit;
    font-size: 0.8em;
    box-shadow: 0 1px 0 rgba(0,0,0,0.1);
  }
</style>
