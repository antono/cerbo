<script lang="ts">
  import { app, activeVault, quickAddVault, dockedPanelWidths, panelSubject, openTemporary, saveTemporaryHere } from '#lib/stores.svelte.js';
  import TemporaryBar from '#lib/TemporaryBar.svelte';
  import PageEditor from '#lib/PageEditor.svelte';
  import ObjectViewer from '#lib/viewers/ObjectViewer.svelte';
  import ObjectDiff from '#lib/ObjectDiff.svelte';
  import VaultHistory from '#lib/VaultHistory.svelte';
  import TrashView from '#lib/TrashView.svelte';
  import RightSidebarPanel from '#lib/RightSidebarPanel.svelte';
  import { actionAvailable, actionById, actionIcon, actionLabel } from '#lib/actions.js';
  import { appActions } from '#lib/action-host.js';
  import { maxPanelWidth, rightPanelMax, RIGHT_MIN } from '#lib/layout.js';
  import { controlTitle } from '#lib/toolbar.js';
  import { IS_MOBILE } from '#lib/platform.js';
  import { viewerById } from '#lib/viewers/registry.js';

  // The edit/preview toggle floats at the bottom right of the editor, on every
  // window width (spec `desktop-window-toolbar`, "Edit and preview toggle").
  const modeAction = actionById('page.mode');
  let modeLabel = $derived(actionLabel(modeAction, appActions));
  let ModeIcon = $derived(actionIcon(modeAction, appActions));

  function toggleMode() {
    if (actionAvailable(modeAction, appActions)) modeAction.run(appActions);
  }

  const viewerEditable = $derived(
    app.viewer ? viewerById(app.viewer.viewer)?.editable === true : app.currentUuid !== null,
  );

  // ── State ─────────────────────────────────────────────────────────────────────

  let isResizingBacklinks = $state(false);

  // ── Derived ───────────────────────────────────────────────────────────────────

  let vault = $derived(activeVault());
  // The open object when it is temporary (spec `temporary-objects`): the main
  // area gets another background and a bar that says so.
  let temporary = $derived(openTemporary());
  // What the right panel is about: the viewer's object, else the open page.
  let subject = $derived(panelSubject());
  // Drawn width of the docked right panel: re-clamped whenever the window
  // resizes, so the editor keeps 360px (spec "Editor keeps its width").
  let rightWidth = $derived(dockedPanelWidths().right);

  // ── Resizing Logic ──────────────────────────────────────────────────────────

  function startBacklinksResize() {
    isResizingBacklinks = true;
    window.addEventListener('mousemove', handleBacklinksResize);
    window.addEventListener('mouseup', stopResizing);
  }

  function handleBacklinksResize(e: MouseEvent) {
    if (!isResizingBacklinks) return;
    // The editor keeps at least 360px (spec "Editor keeps its width").
    const left = dockedPanelWidths().tree;
    const max = maxPanelWidth(window.innerWidth, left, RIGHT_MIN, rightPanelMax(window.innerWidth));
    app.backlinksWidth = Math.max(RIGHT_MIN, Math.min(max, window.innerWidth - e.clientX));
  }

  function stopResizing() {
    isResizingBacklinks = false;
    window.removeEventListener('mousemove', handleBacklinksResize);
    window.removeEventListener('mouseup', stopResizing);
  }
</script>

{#snippet temporaryBar()}
  {#if temporary}
    {@const uuid = temporary.uuid}
    <TemporaryBar
      objectType={temporary.objectType}
      saving={app.savingTemporary === uuid}
      onSave={() => void saveTemporaryHere(uuid)}
      onDiscard={() => (app.confirmDiscardTemporary = uuid)}
    />
  {/if}
{/snippet}

{#snippet modeButton()}
  {#if viewerEditable}
    <button
      class="floating-mode"
      data-testid="floating-mode"
      data-mode={app.editorTab}
      title={controlTitle(modeLabel, modeAction.hotkey)}
      aria-label={modeLabel}
      onclick={toggleMode}
    >
      <ModeIcon size={18} />
    </button>
  {/if}
{/snippet}

{#if app.diff || app.mainView || app.viewer || app.currentUuid}
  <div class="editor-area" class:is-resizing={isResizingBacklinks}>
    {#if app.diff}
      <!-- A change to an object, the agent's turn or a commit's (spec
           `object-types`), in place of its editor or viewer; "Close diff"
           brings it back. Opening any object closes it. -->
      <div class="editor-wrap">
        <ObjectDiff files={app.diff.files} title={app.diff.title} />
      </div>
    {:else if app.mainView === 'history'}
      <!-- The vault history or the trash, in place of the editor or viewer
           (change `add-vault-history`); opening any object closes it. -->
      <div class="editor-wrap">
        <VaultHistory />
      </div>
    {:else if app.mainView === 'trash'}
      <div class="editor-wrap">
        <TrashView />
      </div>
    {:else if app.viewer}
      <!-- An object a viewer plugin shows (a database, say) takes the editor's
           place; opening a page brings the editor back. -->
      <div class="editor-wrap" class:temporary={temporary !== null}>
        {@render temporaryBar()}
        <div class="editor-body">
          <ObjectViewer uuid={app.viewer.uuid} viewer={app.viewer.viewer} />
          {@render modeButton()}
        </div>
      </div>
    {:else if app.currentUuid}
      <!-- Save state is the dot after the title in the window toolbar. -->
      <div class="editor-wrap" class:temporary={temporary !== null}>
        {@render temporaryBar()}
        <div class="editor-body">
          <PageEditor uuid={app.currentUuid} />
          {@render modeButton()}
        </div>
      </div>
    {/if}

    <!-- Right Resize Handle. Docked only in the wide layout; below it the
         panel floats over the editor (PanelOverlay). Its tabs are those of
         the open object's kind (`ObjectKind.rightPanels`). -->
    {#if subject && app.showRightSidebar && app.widthClass === 'wide'}
      <div
        class="resize-handle"
        onmousedown={startBacklinksResize}
        role="separator"
        aria-orientation="vertical"
      ></div>

      <!-- Side Panels -->
      <aside
        class="right-panels"
        aria-label="Right panel"
        style="width: {rightWidth}px;"
        tabindex="-1"
      >
        <RightSidebarPanel uuid={subject.uuid} panels={subject.panels} page={subject.kind === 'page'} />
      </aside>
    {/if}
  </div>
{:else if vault}
  <div class="empty-state">
    <p>Select a page from the sidebar, or create a new one.</p>
  </div>
{:else}
  <div class="empty-state">
    <p>Welcome to Cerbo. Add a vault to begin.</p>
    <!-- On a phone there is no folder to add: New vault is the first step. -->
    {#if !IS_MOBILE}
      <button class="add-vault-btn" onclick={quickAddVault}>
        Add vault to begin
      </button>
    {/if}
    <button class="add-vault-btn" class:secondary={!IS_MOBILE} onclick={() => (app.showNewVault = true)} data-testid="empty-new-vault">
      New vault
    </button>
    <button class="add-vault-btn secondary" onclick={() => (app.showCloneVault = true)} data-testid="empty-clone-vault">
      Add vault from git
    </button>
  </div>
{/if}

<style>
  .editor-area {
    display: flex;
    flex-direction: row; /* Horizontal layout */
    height: 100%;
    min-height: 0;
    width: 100%;
    overflow: hidden;
  }

  .editor-wrap {
    flex: 1;
    min-width: 0;
    height: 100%;
    position: relative;
    display: flex;
    flex-direction: column;
  }

  /* The editor or viewer, under the bar of a temporary object. */
  .editor-body {
    flex: 1;
    min-height: 0;
    position: relative;
  }

  /* A temporary object is drawn on another background, so it is not taken
     for a page of the vault: every surface under it that uses the page
     colours takes the temporary one. */
  .editor-wrap.temporary {
    --bg: var(--temporary-bg);
    --editor-bg: var(--temporary-bg);
    background: var(--temporary-bg);
  }

  .floating-mode {
    position: absolute;
    right: 1rem;
    bottom: 1rem;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border: 1px solid var(--border);
    border-radius: 50%;
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.2);
    cursor: pointer;
  }

  .floating-mode:hover,
  .floating-mode:focus-visible {
    background: var(--accent-hover);
    outline: none;
  }

  .resize-handle {
    width: 1px;
    background: var(--border);
    cursor: col-resize;
    transition: background 0.15s, width 0.15s;
    position: relative;
    z-index: 40;
    flex-shrink: 0;
  }

  .resize-handle:hover, .is-resizing .resize-handle {
    background: var(--primary);
    width: 2px;
  }

  /* Transparent wider target area for the resize handle */
  .resize-handle::after {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: -4px;
    right: -4px;
  }

  .right-panels {
    height: 100%;
    background: var(--sidebar-bg);
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-left: none;
  }

  .is-resizing {
    cursor: col-resize;
    user-select: none;
  }

  .empty-state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--muted-foreground);
    gap: 1rem;
    font-size: 0.95rem;
  }

  .add-vault-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.625rem 1.25rem;
    background: var(--primary);
    color: #fff;
    border: none;
    border-radius: var(--radius);
    font-size: 0.9rem;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.15s, transform 0.1s;
    box-shadow: 0 2px 4px rgba(0,0,0,0.15);
  }

  .add-vault-btn:hover {
    background: var(--primary-hover);
  }

  .add-vault-btn:active {
    transform: translateY(1px);
  }

  .add-vault-btn.secondary {
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    box-shadow: none;
  }

  .add-vault-btn.secondary:hover {
    background: var(--sidebar-bg);
  }
</style>
