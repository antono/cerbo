<script lang="ts">
  /**
   * The sidebar's view selector (spec `desktop-view-switcher`): "All notes",
   * the default view, then the vault's views by title, all as `view_list`
   * returns them (the default view first, with its real uuid; spec
   * `vault-tree-view`). Choosing "All notes" shows the folder tree. The choice is
   * remembered per vault by the store. The app's `Select` keeps it usable by
   * keyboard (arrows, typing a title) and grows for touch.
   */
  import { app, loadViews, setActiveView } from './stores.svelte';
  import { defaultView } from './view-tree';
  import Select from '#lib/components/OptionSelect.svelte';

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
  <Select
    label="Sidebar view"
    title="Sidebar view"
    testid="view-switcher-select"
    value={app.activeViewId ?? builtIn?.uuid ?? ALL_NOTES}
    {options}
    {onChange}
    onOpen={() => void refresh()}
  />
  {#if app.viewError}
    <p class="view-error" data-testid="view-error" title={app.viewError}>This view could not be loaded.</p>
  {/if}
</div>

<style>
  .view-switcher {
    flex-shrink: 0;
    padding: 0.375rem 0.375rem 0.125rem;
  }
  .view-error {
    margin: 0.25rem 0 0;
    font-size: 0.75rem;
    color: #dc2626;
  }
</style>
