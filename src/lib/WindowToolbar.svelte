<script lang="ts">
  /**
   * The one bar at the top of the window (change `unify-window-toolbar`, spec
   * `desktop-window-toolbar`, design D2). Every control runs a registry action
   * (`actions.ts`) through `appActions`, so a click does what its hotkey does.
   *
   * Change `slim-window-toolbar`: no page path or title (the tree and the
   * window title say which page is open), search is an icon, the page menu
   * is the top of ⋯, and the git indicator alone stands for commit and sync.
   *
   * The window has no native frame. `data-tauri-drag-region="deep"` on the bar
   * makes every non-clickable child drag the window and toggle maximize on
   * double-click (Tauri 2.11+); buttons stay clickable and never drag.
   */
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { IS_MOBILE } from './platform';
  import { ChevronDown, Ellipsis, Menu, Plus, X } from 'lucide-svelte';
  import cerboIcon from '../favicon.svg';
  import {
    OVERFLOW_MENU,
    PAGE_MENU,
    actionAvailable,
    actionById,
    actionIcon,
    actionLabel,
    hotkeyText,
    type Action,
  } from './actions';
  import { appActions } from './action-host';
  import { activeVault, app, closeAllDialogs, setError } from './stores.svelte';
  import { newMenuItems } from './object-kinds/menu';
  import { controlTitle, overflowMenuIds, shouldOpenMenu, windowTitle } from './toolbar';
  import RowMenu, { type RowMenuItem } from './RowMenu.svelte';
  import GitStatusIndicator from './GitStatusIndicator.svelte';
  import HistoryButton from './HistoryButton.svelte';
  import TrashIndicator from './TrashIndicator.svelte';

  const vaultSwitch = actionById('vault.switch');
  const vaultAdd = actionById('vault.add');
  const panelLeft = actionById('panel.left');
  const panelRight = actionById('panel.right');
  const back = actionById('nav.back');
  const forward = actionById('nav.forward');
  const search = actionById('search.pages');
  const newPage = actionById('page.new');
  const quit = actionById('app.quit');

  let vault = $derived(activeVault());
  let page = $derived(app.pages.find((p) => p.uuid === app.currentUuid));
  // The object a viewer plugin shows in place of the page (a database, a PDF).
  let viewed = $derived(app.viewer ? app.vaultObjects.find((o) => o.uuid === app.viewer!.uuid) ?? null : null);

  // The toolbar does not name the open page; the window title does (design D2).
  $effect(() => {
    document.title = windowTitle(viewed?.title ?? page?.title ?? null, vault?.name ?? null);
  });

  // Layout for the window width (spec `desktop-responsive-layout`). Narrow
  // keeps ☰, back, search, git, ⋯ and close.
  let narrow = $derived(app.widthClass === 'narrow');
  // Pressed state follows what is on screen: docked panel or open overlay.
  let leftShown = $derived(appActions.showLeftSidebar);
  let rightShown = $derived(appActions.showRightSidebar);

  /** The action's current name and its tooltip with the hotkey. */
  function named(action: Action): { label: string; title: string } {
    const label = actionLabel(action, appActions);
    return { label, title: controlTitle(label, action.hotkey) };
  }

  // Names and tooltips follow the state (Hide/Show page tree).
  let left = $derived(named(panelLeft));
  let b = $derived(named(back));
  let f = $derived(named(forward));
  let s = $derived(named(search));
  let r = $derived(named(panelRight));
  let canBack = $derived(actionAvailable(back, appActions));
  let canForward = $derived(actionAvailable(forward, appActions));
  let canNewPage = $derived(actionAvailable(newPage, appActions));

  function run(action: Action) {
    if (actionAvailable(action, appActions)) action.run(appActions);
  }

  // ── Menus (page ▾ and ⋯), built on the tree's RowMenu (design D3) ───────────

  // Which menu is open lives in `app.toolbarMenu`, so `closeAllDialogs()` closes
  // it and global hotkeys count it as the one transient element; the position
  // and entries stay here.
  type MenuKind = 'more' | 'new';
  let menu = $state<{ kind: MenuKind; x: number; y: number; items: RowMenuItem[] } | null>(null);
  let openMenuKind = $derived(menu && app.toolbarMenu === menu.kind ? menu.kind : null);
  let lastClosed: { kind: string; at: number } | null = null;

  function menuItems(ids: readonly string[]): RowMenuItem[] {
    return ids
      .map((id) => actionById(id))
      .filter((a) => actionAvailable(a, appActions))
      .map((a) => ({
        id: a.id,
        label: actionLabel(a, appActions),
        icon: actionIcon(a, appActions),
        hint: a.hotkey ? hotkeyText(a.hotkey) : undefined,
        danger: a.destructive,
        onSelect: () => a.run(appActions),
      }));
  }

  function itemsFor(kind: MenuKind): RowMenuItem[] {
    const items =
      kind === 'new'
        ? newMenuItems(undefined, { onError: setError })
        : // The page entries lead ⋯ while a page is open (design D1).
          menuItems([...PAGE_MENU, ...overflowMenuIds(OVERFLOW_MENU, app.widthClass)]);
    // RowMenu closes before it runs the entry. A menu closed by picking an
    // entry was not closed by a press on its own button, so it may reopen at
    // once (`shouldOpenMenu` only guards that press).
    return items.map((item) => ({
      ...item,
      onSelect: () => {
        lastClosed = null;
        item.onSelect();
      },
    }));
  }

  function openMenu(kind: MenuKind, e: MouseEvent) {
    if (!shouldOpenMenu(kind, lastClosed, performance.now())) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    // One transient element at a time (spec `application-lifecycle`).
    closeAllDialogs();
    menu = {
      kind,
      x: kind === 'more' ? rect.right : rect.left,
      y: rect.bottom + 4,
      items: itemsFor(kind),
    };
    app.toolbarMenu = kind;
  }

  function closeMenu() {
    if (menu) lastClosed = { kind: menu.kind, at: performance.now() };
    menu = null;
    app.toolbarMenu = null;
  }

  // The window's rounded corners (app.css) apply only to a restored window;
  // `window-maximized` on <html> squares them. A phone has no window to track.
  onMount(() => {
    if (IS_MOBILE) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    const win = getCurrentWindow();
    const sync = async () => {
      const full = (await win.isMaximized()) || (await win.isFullscreen());
      document.documentElement.classList.toggle('window-maximized', full);
    };
    sync().catch(() => {
      // Not running in Tauri: keep the restored look.
    });
    win
      .onResized(() => void sync().catch(() => {}))
      .then((fn) => (disposed ? fn() : (unlisten = fn)))
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  });
</script>

<header class="window-toolbar" class:narrow data-tauri-drag-region="deep" data-testid="window-toolbar" data-width-class={app.widthClass}>
  <!-- Vault menu: opens the selector, or adds the first vault. In the narrow
       layout it moves into the tree drawer. -->
  {#if narrow}
    <!-- no vault control: the drawer has it -->
  {:else if vault}
    {@const v = named(vaultSwitch)}
    <button class="tb-btn vault-btn" data-testid="toolbar-vault" title={v.title} aria-label="{v.label}: {vault.name}" aria-haspopup="dialog" onclick={() => run(vaultSwitch)}>
      <img src={cerboIcon} alt="" width="18" height="18" class="vault-icon" />
      <span class="vault-name">{vault.name}</span>
      <ChevronDown size={12} />
    </button>
  {:else}
    {@const v = named(vaultAdd)}
    <button class="tb-btn vault-btn" data-testid="toolbar-vault" title={v.title} aria-label={v.label} onclick={() => run(vaultAdd)}>
      <img src={cerboIcon} alt="" width="18" height="18" class="vault-icon" />
      <span class="vault-name">Add vault</span>
    </button>
  {/if}

  <button class="tb-btn icon" data-testid="toolbar-left-panel" title={left.title} aria-label="Page tree" aria-pressed={leftShown} onclick={() => run(panelLeft)}>
    {#if narrow}<Menu size={16} />{:else}<panelLeft.icon size={16} />{/if}
  </button>

  <!-- New menu, next to the tree it adds to: one entry per object kind (spec
       `object-creation`); Ctrl+N still makes a page at once. Narrow: in the drawer. -->
  {#if !narrow}
    <button
      class="tb-btn icon"
      data-testid="toolbar-new"
      title="New…"
      aria-label="New"
      aria-haspopup="menu"
      aria-expanded={openMenuKind === 'new'}
      disabled={!canNewPage}
      onclick={(e) => openMenu('new', e)}
    >
      <Plus size={16} />
    </button>
  {/if}

  <button class="tb-btn icon" data-testid="toolbar-back" title={b.title} aria-label={b.label} disabled={!canBack} onclick={() => run(back)}>
    <back.icon size={16} />
  </button>
  {#if !narrow}
    <button class="tb-btn icon" data-testid="toolbar-forward" title={f.title} aria-label={f.label} disabled={!canForward} onclick={() => run(forward)}>
      <forward.icon size={16} />
    </button>
  {/if}

  <div class="spacer"></div>

  <!-- Search is a dialog: an icon opens it (spec "Search field"). -->
  <button class="tb-btn icon" data-testid="toolbar-search" title={s.title} aria-label={s.label} onclick={() => appActions.openSearch('')}>
    <search.icon size={16} />
  </button>

  <!-- Git status of a git-backed vault; opens Commit & sync. -->
  {#if vault}
    <GitStatusIndicator />
    <!-- The vault history (git-backed vaults) and the trash (every vault),
         shown in the main area (change `add-vault-history`). -->
    <HistoryButton />
    <TrashIndicator />
  {/if}

  <!-- Narrow: the right panel toggle is in ⋯. The edit/preview toggle floats
       over the editor (routes/+page.svelte). -->
  {#if !narrow}
    <button class="tb-btn icon" data-testid="toolbar-right-panel" title={r.title} aria-label="Right panel" aria-pressed={rightShown} onclick={() => run(panelRight)}>
      <panelRight.icon size={16} />
    </button>
  {/if}

  <button
    class="tb-btn icon more-btn"
    data-testid="toolbar-more"
    title={app.pageUnsaved ? 'More actions (unsaved changes)' : 'More actions'}
    aria-label="More actions"
    aria-haspopup="menu"
    aria-expanded={openMenuKind === 'more'}
    onclick={(e) => openMenu('more', e)}
  >
    <Ellipsis size={16} />
    {#if app.pageUnsaved}
      <span class="save-dot" data-testid="toolbar-save-dot" role="status" aria-label="Unsaved changes"></span>
    {/if}
  </button>

  <!-- Quit: a mobile build has none, Android and iOS apps do not quit themselves. -->
  {#if !IS_MOBILE}
    <span class="close-sep" aria-hidden="true"></span>

    <button class="tb-close" data-testid="toolbar-close" title={controlTitle('Quit Cerbo', quit.hotkey)} aria-label="Quit Cerbo" onclick={() => run(quit)}>
      <X size={16} />
    </button>
  {/if}
</header>

{#if menu && openMenuKind}
  <RowMenu x={menu.x} y={menu.y} items={menu.items} label={menu.kind === 'new' ? 'New' : 'More actions'} onClose={closeMenu} />
{/if}

<style>
  .window-toolbar {
    display: flex;
    align-items: center;
    gap: 0.125rem;
    height: var(--titlebar-height);
    flex-shrink: 0;
    padding-left: 0.375rem;
    background: var(--sidebar-bg);
    border-bottom: 1px solid var(--border);
    user-select: none;
    -webkit-user-select: none;
    font-size: 0.8125rem;
    color: var(--muted-foreground);
    overflow: hidden;
  }

  .tb-btn {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    height: 28px;
    padding: 0 0.4rem;
    flex-shrink: 0;
    background: none;
    border: none;
    border-radius: var(--radius);
    color: var(--muted-foreground);
    font: inherit;
    cursor: pointer;
    transition: background 0.15s, color 0.15s;
  }

  .tb-btn.icon {
    width: 28px;
    padding: 0;
    justify-content: center;
  }

  .tb-btn:hover:not(:disabled),
  .tb-btn:focus-visible {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  .tb-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .tb-btn[aria-pressed='true'] {
    background: var(--accent);
    color: var(--fg);
  }

  .vault-btn {
    max-width: 14rem;
    font-weight: 600;
    color: var(--fg);
  }

  .vault-icon {
    flex-shrink: 0;
    display: block;
  }

  .vault-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .more-btn {
    position: relative;
  }

  /* Unsaved changes of the open page (spec "Save state in the toolbar"). */
  .save-dot {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--primary);
  }

  .spacer {
    flex: 1;
    min-width: 0.5rem;
    align-self: stretch;
  }

  /* Narrow layout: touch-sized targets (spec "Narrow layout": at least 32px). */
  .window-toolbar.narrow .tb-btn {
    height: 32px;
  }

  .window-toolbar.narrow .tb-btn.icon {
    width: 32px;
  }

  .window-toolbar.narrow .tb-close {
    width: 36px;
  }

  /* Touch screens: 44px targets in a 52px bar (`--titlebar-height`). */
  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .window-toolbar {
      font-size: 0.9375rem;
      padding-left: 0.5rem;
      gap: 0.25rem;
    }
    .tb-btn,
    .window-toolbar.narrow .tb-btn {
      height: var(--tap-target);
      padding: 0 0.6rem;
    }
    .tb-btn.icon,
    .window-toolbar.narrow .tb-btn.icon {
      width: var(--tap-target);
      padding: 0;
    }
    .window-toolbar.narrow .tb-close,
    .tb-close {
      width: 52px;
    }
  }

  .close-sep {
    flex-shrink: 0;
    width: 1px;
    height: 18px;
    margin: 0 0.25rem;
    background: var(--border);
  }

  .tb-close {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 100%;
    flex-shrink: 0;
    padding: 0;
    background: none;
    border: none;
    cursor: pointer;
    color: var(--muted-foreground);
    transition: background 0.15s, color 0.15s;
  }

  .tb-close:hover,
  .tb-close:focus-visible {
    background: #ef4444;
    color: #fff;
    outline: none;
  }
</style>
