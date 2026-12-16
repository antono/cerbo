<script lang="ts">
  /**
   * Panels that float over the editor (spec `desktop-responsive-layout`,
   * design D4, D8): the narrow tree drawer, the medium floating right panel
   * and the narrow bottom sheet. Only `app.overlay` opens them; the docked
   * state in `app.showLeftSidebar` / `app.showRightSidebar` is never touched.
   *
   * Rendered inside `.app-shell` (below the toolbar), so the toolbar toggles
   * stay usable and close their own overlay.
   */
  import { fade, fly } from 'svelte/transition';
  import { ChevronDown, Plus } from 'lucide-svelte';
  import cerboIcon from '../favicon.svg';
  import { actionAvailable, actionById, actionLabel } from './actions';
  import { appActions } from './action-host';
  import { activeVault, app, closeAllDialogs, closeOverlay, panelSubject, setError } from './stores.svelte';
  import { newMenuItems } from './object-kinds/menu';
  import RowMenu, { type RowMenuItem } from './RowMenu.svelte';
  import { controlTitle } from './toolbar';
  import PageList from './PageList.svelte';
  import RightSidebarPanel from './RightSidebarPanel.svelte';

  const vaultSwitch = actionById('vault.switch');
  const vaultAdd = actionById('vault.add');
  const newPage = actionById('page.new');

  let vault = $derived(activeVault());

  let narrow = $derived(app.widthClass === 'narrow');
  let drawerOpen = $derived(narrow && app.overlay === 'tree');
  // The object the right panel is about: a viewer's object or the open page.
  let subject = $derived(panelSubject());
  let floatingOpen = $derived(app.widthClass === 'medium' && app.overlay === 'right' && !!subject);
  let sheetOpen = $derived(narrow && app.overlay === 'right' && !!subject);
  let anyOpen = $derived(drawerOpen || floatingOpen || sheetOpen);
  // The drawer's page list appears once the slide-in has finished.
  let drawerListReady = $state(false);

  function runVault() {
    const action = vault ? vaultSwitch : vaultAdd;
    if (actionAvailable(action, appActions)) action.run(appActions);
  }

  // The drawer's New menu (spec `object-creation`): the toolbar's New
  // button is not shown on a narrow window.
  let newMenu = $state<{ x: number; y: number; items: RowMenuItem[] } | null>(null);

  function openNewMenu(e: MouseEvent) {
    if (!actionAvailable(newPage, appActions)) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    closeAllDialogs();
    newMenu = { x: rect.right, y: rect.bottom + 4, items: newMenuItems(undefined, { onError: setError }) };
    app.toolbarMenu = 'new';
  }

  function closeNewMenu() {
    newMenu = null;
    if (app.toolbarMenu === 'new') app.toolbarMenu = null;
  }

  // Another transient element (a dialog, a hotkey) closes the menu.
  $effect(() => {
    if (app.toolbarMenu !== 'new' && newMenu) newMenu = null;
  });

  /**
   * A click outside the overlay closes it and goes no further, so it never
   * edits the page under it (spec "Overlays close predictably").
   */
  function onBackdropPointerDown(e: PointerEvent) {
    e.preventDefault();
    e.stopPropagation();
    closeOverlay();
  }

  // The right panel needs an open object; with none there is nothing to float.
  $effect(() => {
    if (app.overlay === 'right' && !subject) closeOverlay();
  });
</script>

{#if anyOpen}
  <div
    class="overlay-backdrop"
    class:dim={narrow}
    data-testid="overlay-backdrop"
    role="presentation"
    onpointerdown={onBackdropPointerDown}
    transition:fade={{ duration: 120 }}
  ></div>
{/if}

{#if drawerOpen}
  <aside
    class="tree-drawer"
    data-testid="tree-drawer"
    aria-label="Page tree"
    style="width: min({app.sidebarWidth}px, calc(100% - 48px));"
    transition:fly={{ x: -280, duration: 160 }}
    onintroend={() => (drawerListReady = true)}
    onoutrostart={() => (drawerListReady = false)}
  >
    <div class="drawer-top">
      <button
        class="drawer-btn vault-btn"
        data-testid="drawer-vault"
        title={controlTitle(vault ? actionLabel(vaultSwitch, appActions) : 'Add vault', (vault ? vaultSwitch : vaultAdd).hotkey)}
        aria-label={vault ? `${actionLabel(vaultSwitch, appActions)}: ${vault.name}` : 'Add vault'}
        onclick={runVault}
      >
        <img src={cerboIcon} alt="" width="18" height="18" class="vault-icon" />
        <span class="vault-name">{vault ? vault.name : 'Add vault'}</span>
        {#if vault}<ChevronDown size={12} />{/if}
      </button>
      <button
        class="drawer-btn icon"
        data-testid="drawer-new"
        title="New…"
        aria-label="New"
        aria-haspopup="menu"
        aria-expanded={newMenu !== null}
        disabled={!actionAvailable(newPage, appActions)}
        onclick={openNewMenu}
      >
        <Plus size={16} />
      </button>
    </div>
    <div class="drawer-list">
      <!-- Mounted after the slide-in ends: building every row inside the
           animation blocks its first frames, which looked like a slow drawer. -->
      {#if vault && drawerListReady}
        <PageList />
      {/if}
    </div>
  </aside>
{/if}

{#if floatingOpen && subject}
  <aside
    class="right-float"
    data-testid="right-panel-overlay"
    aria-label="Right panel"
    style="width: min({app.backlinksWidth}px, calc(100% - 48px));"
    transition:fly={{ x: 280, duration: 160 }}
  >
    <RightSidebarPanel uuid={subject.uuid} panels={subject.panels} page={subject.kind === 'page'} />
  </aside>
{/if}

{#if sheetOpen && subject}
  <section class="right-sheet" data-testid="right-panel-sheet" aria-label="Right panel" transition:fly={{ y: 300, duration: 180 }}>
    <RightSidebarPanel uuid={subject.uuid} panels={subject.panels} page={subject.kind === 'page'} />
  </section>
{/if}

{#if newMenu}
  <RowMenu x={newMenu.x} y={newMenu.y} items={newMenu.items} label="New" onClose={closeNewMenu} />
{/if}

<style>
  .overlay-backdrop {
    position: absolute;
    inset: 0;
    z-index: 60;
    background: transparent;
  }

  .overlay-backdrop.dim {
    background: rgba(0, 0, 0, 0.3);
  }

  .tree-drawer,
  .right-float,
  .right-sheet {
    position: absolute;
    z-index: 70;
    background: var(--sidebar-bg);
    /* A small shadow: a 28px blur repaints on every frame of the slide. */
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    /* Own compositor layer for the slide, and no layout leaking out of it. */
    will-change: transform;
    contain: layout paint;
  }

  .tree-drawer {
    top: 0;
    bottom: 0;
    left: 0;
    border-right: 1px solid var(--border);
  }

  .drawer-top {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.375rem;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .drawer-btn {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    height: 32px;
    padding: 0 0.5rem;
    background: none;
    border: none;
    border-radius: var(--radius);
    color: var(--muted-foreground);
    font: inherit;
    font-size: 0.8125rem;
    cursor: pointer;
  }

  .drawer-btn.icon {
    width: 32px;
    padding: 0;
    justify-content: center;
    flex-shrink: 0;
  }

  .drawer-btn:hover:not(:disabled),
  .drawer-btn:focus-visible {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  .drawer-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .vault-btn {
    flex: 1;
    min-width: 0;
    font-weight: 600;
    color: var(--fg);
  }

  .vault-icon {
    flex-shrink: 0;
    display: block;
  }

  .vault-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .drawer-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    -webkit-overflow-scrolling: touch;
  }

  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .drawer-btn {
      height: 44px;
    }
    .drawer-btn.icon {
      width: 44px;
    }
  }

  .right-float {
    top: 0;
    bottom: 0;
    right: 0;
    border-left: 1px solid var(--border);
  }

  .right-sheet {
    left: 0;
    right: 0;
    bottom: 0;
    height: 60%;
    border-top: 1px solid var(--border);
    border-radius: 12px 12px 0 0;
  }
</style>
