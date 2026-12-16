<script lang="ts">
  /**
   * The sidebar's view selector (spec `desktop-view-switcher`): "All notes",
   * the default view, then the vault's views by title, all as `view_list`
   * returns them (the default view first, with its real uuid; spec
   * `vault-tree-view`). Choosing "All notes" shows the folder tree. The choice is
   * remembered per vault by the store. The app's `Select` keeps it usable by
   * keyboard (arrows, typing a title) and grows for touch.
   *
   * A view of the person's own gets a ⋯ menu with Rename view and Delete view
   * (spec `object-creation`); "All notes" has none.
   */
  import { Ellipsis, ListFilter } from 'lucide-svelte';
  import { app, customActiveView, inView, loadViews, setActiveView, setTypeShown, treeTypes } from './stores.svelte';
  import { typeFilterLabel } from './object-icons';
  import { defaultView } from './view-tree';
  import { actionById, actionIcon, actionLabel } from './actions';
  import { appActions } from './action-host';
  import Select from '#lib/components/OptionSelect.svelte';
  import RowMenu, { type RowMenuItem } from './RowMenu.svelte';

  const VIEW_MENU = ['view.rename', 'view.delete'] as const;

  const ownView = $derived(customActiveView());

  // The type filter of "All notes" (spec `object-tree`, "Type filter"): one
  // checkbox per type present in the vault. It stays open while toggling.
  let filterMenu = $state<{ x: number; y: number } | null>(null);
  const filtering = $derived(treeTypes().some((t) => app.hiddenTypes.includes(t)));
  const filterItems = $derived<RowMenuItem[]>(
    treeTypes().map((type) => {
      const shown = !app.hiddenTypes.includes(type);
      return {
        id: `filter:${type}`,
        label: typeFilterLabel(type),
        checked: shown,
        keepOpen: true,
        onSelect: () => void setTypeShown(type, !shown),
      };
    }),
  );

  function openFilter(e: MouseEvent) {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    filterMenu = { x: rect.right, y: rect.bottom + 4 };
  }
  let menu = $state<{ x: number; y: number; items: RowMenuItem[] } | null>(null);

  function openMenu(e: MouseEvent) {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const items = VIEW_MENU.map((id) => actionById(id)).map((a) => ({
      id: a.id,
      label: actionLabel(a, appActions),
      icon: actionIcon(a, appActions),
      danger: a.destructive,
      onSelect: () => a.run(appActions),
    }));
    menu = { x: rect.right, y: rect.bottom + 4, items };
  }

  /** The default view's entry; a vault without an id has none, and gets a plain "All notes". */
  const builtIn = $derived(defaultView(app.views));

  /** The list is refreshed when the selector is used: an agent may have added or removed a view. */
  async function refresh() {
    await loadViews();
    if (app.activeViewId && !app.views.some((v) => v.uuid === app.activeViewId)) await setActiveView(null);
  }

  const ALL_NOTES = '__all-notes__';

  let options = $derived([
    ...(builtIn ? [] : [{ value: ALL_NOTES, label: 'All notes' }]),
    ...app.views.map((v) => ({ value: v.uuid, label: v.title })),
  ]);

  function onChange(value: string) {
    void setActiveView(value === ALL_NOTES ? null : value);
  }
</script>

<div class="view-switcher" data-testid="view-switcher">
  <div class="row">
    <div class="select">
      <Select
        label="Sidebar view"
        title="Sidebar view"
        testid="view-switcher-select"
        value={app.activeViewId ?? builtIn?.uuid ?? ALL_NOTES}
        {options}
        {onChange}
        onOpen={() => void refresh()}
      />
    </div>
    {#if !inView()}
      <button
        type="button"
        class="menu-btn"
        class:active={filtering}
        data-testid="tree-filter"
        title="Show types"
        aria-label="Show types"
        aria-haspopup="menu"
        aria-expanded={filterMenu !== null}
        onclick={openFilter}
      >
        <ListFilter size={16} />
      </button>
    {/if}
    {#if ownView}
      <button
        type="button"
        class="menu-btn"
        data-testid="view-menu"
        title="View menu"
        aria-label="View menu: {ownView.title}"
        aria-haspopup="menu"
        aria-expanded={menu !== null}
        onclick={openMenu}
      >
        <Ellipsis size={16} />
      </button>
    {/if}
  </div>
  {#if app.viewError}
    <p class="view-error" data-testid="view-error" title={app.viewError}>This view could not be loaded.</p>
  {/if}
</div>

{#if menu}
  <RowMenu x={menu.x} y={menu.y} items={menu.items} label="View menu" onClose={() => (menu = null)} />
{/if}
{#if filterMenu}
  <RowMenu x={filterMenu.x} y={filterMenu.y} items={filterItems} label="Show types" onClose={() => (filterMenu = null)} />
{/if}

<style>
  .view-switcher {
    flex-shrink: 0;
    padding: 0.375rem 0.375rem 0.125rem;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  .select {
    flex: 1;
    min-width: 0;
  }
  .menu-btn {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 2rem;
    min-height: 2rem;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .menu-btn.active {
    color: var(--primary);
  }
  .menu-btn:hover {
    background: var(--accent-hover);
    color: var(--fg);
  }
  .view-error {
    margin: 0.25rem 0 0;
    font-size: 0.75rem;
    color: #dc2626;
  }
</style>
