<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { ModeWatcher, mode, setMode } from 'mode-watcher';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { FolderOpen, FolderPlus, FolderX, GitBranch, Plus, X } from 'lucide-svelte';
  import { IS_MOBILE } from '#lib/platform.js';
import { installLinkGuard } from '#lib/link-guard.js';
import { installLinkPreview } from '#lib/link-preview.js';
import { installTouchpadPinch } from '#lib/touchpad-pinch.js';
  import { syncSystemBars } from '#lib/android-bars.js';
  import cerboIcon from '../favicon.svg';
  import { app, loadVaults, checkPendingMove, loadUiSettings, saveUiSettings, openVault, quickAddVault, showVaultFolder, askRemoveVaults, refreshMissingVaults, closeAllDialogs, closeOverlay, setWindowWidth, dockedPanelWidths, setError, initVaultObjectEvents, openPendingSystemLink, initSystemLinks } from '#lib/stores.svelte.js';
  import { listen } from '@tauri-apps/api/event';
  import { GUIDE_WARNING_EVENT, guideWarningMessage } from '#lib/guide-warnings.js';
  import PageList from '#lib/PageList.svelte';
  import GlobalSearch from '#lib/GlobalSearch.svelte';
  import RenamePageDialog from '#lib/RenamePageDialog.svelte';
  import MovePageDialog from '#lib/MovePageDialog.svelte';
  import RenameFolderDialog from '#lib/RenameFolderDialog.svelte';
  import NewFolderDialog from '#lib/NewFolderDialog.svelte';
  import ImportVaultDialog from '#lib/ImportVaultDialog.svelte';
  import KeyboardHelp from '#lib/KeyboardHelp.svelte';
  import SelectionMenu from '#lib/agent/SelectionMenu.svelte';
  import SelectionBubble from '#lib/agent/SelectionBubble.svelte';
  import CommentDialog from '#lib/agent/CommentDialog.svelte';
  import { AGENT_CONTEXT_AVAILABLE } from '#lib/agent/context.svelte.js';
  import SparqlConsole from '#lib/SparqlConsole.svelte';
  import { loadObjectTypes } from '#lib/object-types.js';
  import GitCredentialsDialog from '#lib/GitCredentialsDialog.svelte';
  import CloneVaultDialog from '#lib/CloneVaultDialog.svelte';
  import NewVaultDialog from '#lib/NewVaultDialog.svelte';
  import MoveOfferBar from '#lib/MoveOfferBar.svelte';
  import CommitDialog from '#lib/CommitDialog.svelte';
  import AboutDialog from '#lib/AboutDialog.svelte';
  import ZoomViewer from '#lib/zoom/ZoomViewer.svelte';
  import VaultInfoDialog from '#lib/VaultInfoDialog.svelte';
  import RemoteChangesNotice from '#lib/RemoteChangesNotice.svelte';
  import SyncConflictsDialog from '#lib/SyncConflictsDialog.svelte';
  import GitSignInDialog from '#lib/GitSignInDialog.svelte';
  import SshQuestionDialog from '#lib/SshQuestionDialog.svelte';
  import GitIdentityDialog from '#lib/GitIdentityDialog.svelte';
  import { authState, sshState } from '#lib/git-auth.svelte.js';
  import { syncState, initGitEvents, checkStoppedSync } from '#lib/git-sync.svelte.js';
  import ExitConfirmation from '#lib/ExitConfirmation.svelte';
  import DeletePageDialog from '#lib/DeletePageDialog.svelte';
  import RenameObjectDialog from '#lib/RenameObjectDialog.svelte';
  import { ListTree } from 'lucide-svelte';
  import { renameView, renameObject, treeEntries } from '#lib/stores.svelte.js';
  import { rowIcon, rowTypeLabel } from '#lib/object-icons.js';
  import DeleteViewDialog from '#lib/DeleteViewDialog.svelte';
  import VaultRemoveDialog from '#lib/VaultRemoveDialog.svelte';
  import MigrationDialog from '#lib/MigrationDialog.svelte';
  import NotFetchedDialog from '#lib/NotFetchedDialog.svelte';
  import FolderRenameDialog from '#lib/FolderRenameDialog.svelte';
  import WindowToolbar from '#lib/WindowToolbar.svelte';
  import PanelOverlay from '#lib/PanelOverlay.svelte';
  import { agentStore, initAgentStore } from '#lib/agent/store.svelte.js';
  import ConfirmationDialog from '#lib/ConfirmationDialog.svelte';
  import { AGENT_EVENT } from '#lib/agent/events.js';
  import { TEMPORARY_TEXT } from '#lib/temporary.js';
  import { initTemporary, discardTemporary } from '#lib/stores.svelte.js';
  import { dockedWidths, maxPanelWidth } from '#lib/layout.js';
  import { splitVaultPath } from '#lib/vault-path.js';
  import { isInputFocused, confirmationOpen, anyDialogOpen as transientOpen } from '#lib/hotkeys.js';
  import { dispatchHotkey, pressedKey } from '#lib/actions.js';
  import { appActions } from '#lib/action-host.js';
  import '../app.css';

  let { children } = $props();

  // Focusable panel refs
  let sidebarEl = $state<HTMLElement | null>(null);
  // The hidden sidebar comes back while the pointer rests at the left edge
  // (spec `sidebar-navigation`, "The hidden sidebar comes back at the left
  // edge"); it is not a change of the person's show/hide choice.
  let sidebarPeek = $state(false);
  // A pointer only: a touch screen has no resting pointer at an edge.
  $effect(() => {
    const onMove = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse') return;
      if (app.widthClass === 'narrow') return;
      if (!app.showLeftSidebar && e.clientX <= 8) {
        sidebarPeek = true;
        return;
      }
      // The sidebar appeared under a still pointer: a leave is judged by the
      // pointer moving past its right edge, not by mouseleave alone. While
      // the peeked panel slides in, its live right edge is still travelling:
      // judge by where the settled panel ends.
      if (sidebarPeek) {
        const right = app.showLeftSidebar
          ? (sidebarEl?.getBoundingClientRect().right ?? 0)
          : peekWidth;
        if (e.clientX > right) sidebarPeek = false;
      }
    };
    window.addEventListener('pointermove', onMove);
    return () => window.removeEventListener('pointermove', onMove);
  });
  let mainEl = $state<HTMLElement | null>(null);
  let vaultSelectorEl = $state<HTMLElement | null>(null);
  let selectedVaultIndex = $state(0);

  /** Any dialog, search, the vault selector or a toolbar menu is open (confirmations included). */
  function anyDialogOpen(): boolean {
    return transientOpen(app);
  }

  // Width class from one ResizeObserver (design D4): the layout follows the
  // window while it is being resized, without a reload.
  // It watches <html>, the whole window.
  // A mobile build marks <html>: app.css hides keyboard shortcut hints there.
  if (IS_MOBILE) document.documentElement.classList.add('mobile');

  onMount(() => {
    setWindowWidth(document.documentElement.clientWidth || window.innerWidth);
    const observer = new ResizeObserver((entries) => {
      const width = entries[0]?.contentRect.width;
      if (width) setWindowWidth(width);
    });
    observer.observe(document.documentElement);
    return () => observer.disconnect();
  });

  // Overlays close on Esc (spec `desktop-responsive-layout`, "Overlays close
  // predictably"). Captured before the editor sees it, so Esc closes the
  // drawer or panel and does not also leave edit mode.
  $effect(() => {
    function closeOverlayOnEscape(e: KeyboardEvent) {
      if (e.key !== 'Escape' || app.overlay === null || anyDialogOpen()) return;
      // Esc closes the innermost element first: a tree row menu, a popover
      // or a dropdown (the agent's model list) or a tree drag inside the drawer handles it
      // and the drawer stays open.
      if (document.querySelector('.row-menu, [data-slot="popover-content"], [data-slot="select-content"]') || document.body.classList.contains('tree-dragging')) return;
      e.preventDefault();
      e.stopPropagation();
      closeOverlay();
    }
    window.addEventListener('keydown', closeOverlayOnEscape, true);
    return () => window.removeEventListener('keydown', closeOverlayOnEscape, true);
  });

  // Picking a page in the narrow tree drawer closes the drawer.
  let lastUuid: string | null = null;
  $effect(() => {
    const uuid = app.currentUuid;
    untrack(() => {
      if (uuid !== lastUuid && app.overlay === 'tree') closeOverlay();
      lastUuid = uuid;
    });
  });

  // The agent store outlives the Agent tab: an approval that arrives while the
  // panel is hidden still marks the tab. It follows the open vault.
  // No link may load a web page in place of the app; hovering one shows its address.
  onMount(() => {
    const stopGuard = installLinkGuard();
    const stopPreview = installLinkPreview();
    const stopPinch = installTouchpadPinch();
    return () => {
      stopGuard();
      stopPreview();
      stopPinch();
    };
  });

  onMount(() => {
    initAgentStore();
    return () => agentStore.dispose();
  });

  // A change that could not update README.md or AGENTS.md (broken Cerbo
  // markers) still succeeds; the backend names the file here.
  onMount(() => {
    const unlisten = listen<string[]>(GUIDE_WARNING_EVENT, (event) => {
      const message = guideWarningMessage(event.payload);
      if (message) setError(message);
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  });
  $effect(() => {
    const vault = app.activeVaultId;
    untrack(() => void agentStore.setVault(vault));
  });

  // Temporary objects an agent makes open at once (spec `temporary-objects`).
  onMount(() => {
    const unlisten = initTemporary(AGENT_EVENT);
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  // Objects added, removed or renamed outside the app (spec `vault-outside-changes`).
  onMount(() => {
    const unlisten = initVaultObjectEvents();
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  // Remote changes and sync conflicts (add-vault-git 9.3, 9.4): listen first,
  // then let the daemon announce remote heads; a sync stopped earlier shows
  // when its vault opens.
  onMount(() => {
    void initGitEvents();
  });
  $effect(() => {
    const vault = app.activeVaultId;
    untrack(() => void checkStoppedSync(vault));
  });

  onMount(async () => {
    // The object types come from core before anything names one.
    await loadObjectTypes().catch((e) => console.error('Failed to read the object types:', e));
    await loadUiSettings();
    setMode(app.theme as 'light' | 'dark' | 'system');
    await loadVaults();
    // A move cut short is offered to finish (its vault may not open until then).
    await checkPendingMove();
    if (app.activeVaultId) {
      await openVault(app.activeVaultId);
    }
    // A cerbo: link Cerbo was started with, then those handed over later
    // (spec `os-link-handler`).
    await openPendingSystemLink();
    stopSystemLinks = initSystemLinks();
  });
  let stopSystemLinks: Promise<() => void> | null = null;
  onDestroy(() => void stopSystemLinks?.then((stop) => stop()));

  // Global keydown listener. App hotkeys come from the action registry
  // (`actions.ts`); only Escape and preview scrolling are handled here.
  $effect(() => {
    function handleKeydown(e: KeyboardEvent) {
      // 1. Escape: Close active dialogs/forms
      if (e.key === 'Escape') {
        if (app.showSearch || app.showVaultSelector || app.showHelp || app.renameUuid || app.confirmDeleteUuid || app.showSparqlConsole || app.showGitCredentials || app.moveUuid || app.renameFolderPath || app.showNewFolder || app.renameViewUuid || app.renameObjectUuid) {
          closeAllDialogs();
          return;
        }
      }

      // Confirmation dialogs and the migration dialog own their own keyboard handling.
      if (confirmationOpen(app) || app.migration || app.notFetched || app.folderRename) return;

      const inputFocused = isInputFocused();
      if (dispatchHotkey(e, { dialogOpen: anyDialogOpen(), inputFocused, editorTab: app.editorTab }, appActions)) return;

      if (anyDialogOpen()) return;

      // Preview scrolling, vim-style: j/ArrowDown down, k/ArrowUp up.
      // `pressedKey` reads the physical key on a Cyrillic layout (`о` -> j).
      if (app.editorTab === 'preview' && !inputFocused && !e.ctrlKey && !e.metaKey && !e.altKey) {
        const k = pressedKey(e);
        if ((k === 'j' && !e.shiftKey) || e.key === 'ArrowDown') {
          e.preventDefault();
          const renderer = document.querySelector('[data-testid="page-preview"]') as HTMLElement;
          if (renderer) renderer.scrollBy({ top: 100, behavior: 'smooth' });
          return;
        }
        if ((k === 'k' && !e.shiftKey) || e.key === 'ArrowUp') {
          e.preventDefault();
          const renderer = document.querySelector('[data-testid="page-preview"]') as HTMLElement;
          if (renderer) renderer.scrollBy({ top: -100, behavior: 'smooth' });
          return;
        }
      }
    }

    window.addEventListener('keydown', handleKeydown);
    return () => window.removeEventListener('keydown', handleKeydown);
  });

  $effect(() => {
    // Synchronize Tauri window theme with app theme
    if (mode.current) {
      app.theme = mode.current;
      const win = getCurrentWindow();
      win.setTheme(mode.current === 'dark' ? 'dark' : 'light').catch(() => {
        // Ignore errors if not running in Tauri or permission denied
      });
      // Android's bars, once the new theme's colors are applied.
      const dark = mode.current === 'dark';
      requestAnimationFrame(() => syncSystemBars(dark));
    }
  });

  let vault = $derived(app.vaults.find((v) => v.id === app.activeVaultId));
  // Drawn width of the docked tree: re-clamped whenever the window resizes.
  let treeWidth = $derived(dockedPanelWidths().tree);
  // A peeked tree floats over the editor, so `dockedPanelWidths` (0 while the
  // sidebar is hidden) is not its width: it uses the stored width, clamped.
  let peekWidth = $derived(dockedWidths(app.windowWidth, app.sidebarWidth, 0).tree);

  $effect(() => {
    if (!app.showVaultSelector) return;
    selectedVaultIndex = Math.max(0, app.vaults.findIndex((v) => v.id === app.activeVaultId));
    vaultSelectorEl?.focus();
    void refreshMissingVaults();
  });

  // ── Resizing Logic ──────────────────────────────────────────────────────────

  let isResizingSidebar = $state(false);

  function startSidebarResize() {
    isResizingSidebar = true;
    window.addEventListener('mousemove', handleSidebarResize);
    window.addEventListener('mouseup', stopResizing);
  }

  function handleSidebarResize(e: MouseEvent) {
    if (!isResizingSidebar) return;
    // Enforce min/max constraints
    // The editor keeps at least 360px (spec "Editor keeps its width").
    const right = dockedPanelWidths().right;
    app.sidebarWidth = Math.max(200, Math.min(maxPanelWidth(window.innerWidth, right, 200, 600), e.clientX));
  }

  function stopResizing() {
    isResizingSidebar = false;
    window.removeEventListener('mousemove', handleSidebarResize);
    window.removeEventListener('mouseup', stopResizing);
    saveUiSettings();
  }

  function handleVaultSelectorKeydown(e: KeyboardEvent) {
    e.stopPropagation();

    if (e.key === 'Escape') {
      e.preventDefault();
      app.showVaultSelector = false;
      return;
    }

    if (!app.vaults.length) {
      if (e.key === 'Enter') {
        e.preventDefault();
        app.showVaultSelector = false;
        void quickAddVault();
      }
      return;
    }

    if (e.key === 'ArrowDown' || e.key === 'j') {
      e.preventDefault();
      selectedVaultIndex = (selectedVaultIndex + 1) % app.vaults.length;
      return;
    }

    if (e.key === 'ArrowUp' || e.key === 'k') {
      e.preventDefault();
      selectedVaultIndex = (selectedVaultIndex - 1 + app.vaults.length) % app.vaults.length;
      return;
    }

    if (e.key === 'Home') {
      e.preventDefault();
      selectedVaultIndex = 0;
      return;
    }

    if (e.key === 'End') {
      e.preventDefault();
      selectedVaultIndex = app.vaults.length - 1;
      return;
    }

    // Delete asks to remove the selected vault from the list, as its ✕ does.
    if (e.key === 'Delete') {
      e.preventDefault();
      const selected = app.vaults[selectedVaultIndex];
      if (selected) askRemoveVaults([selected.id], { fromSelector: true });
      return;
    }

    if (e.key === 'Enter') {
      e.preventDefault();
      const selected = app.vaults[selectedVaultIndex];
      if (selected && app.missingVaultIds.includes(selected.id)) {
        askRemoveVaults([selected.id], { fromSelector: true });
      } else if (selected) {
        void openVault(selected.id).then(() => {
          app.showVaultSelector = false;
        });
      }
    }
  }

  function selectVault(vaultId: string) {
    // A vault whose folder is gone cannot open: offer to remove it instead.
    if (app.missingVaultIds.includes(vaultId)) {
      askRemoveVaults([vaultId], { fromSelector: true });
      return;
    }
    void openVault(vaultId).then(() => {
      app.showVaultSelector = false;
    });
  }
</script>

<!-- `light` on <html> for the light theme: app.css applies the dark colors on
     a system in dark mode unless :root has it (phones in dark mode stayed dark). -->
<ModeWatcher lightClassNames={['light']} />

<WindowToolbar />

<!-- A move or folder rename cut short is offered to finish (spec `vault-storage`). -->
<MoveOfferBar />

<div class="app-shell" class:is-resizing={isResizingSidebar}>
  <!-- Sidebar: hidden with Ctrl+\ (spec `keyboard-shortcuts`). Docked in the
       wide and medium layouts; a drawer (PanelOverlay) in the narrow one. -->
  {#snippet pageList()}
    <!-- Page list -->
    <div class="page-list-wrap">
      {#if vault}
        <PageList />
      {:else}
        <div class="no-vault">
          <p>Add a vault to get started.</p>
          <button class="primary-btn" onclick={() => void quickAddVault()}>Add Vault</button>
        </div>
      {/if}
    </div>
  {/snippet}
  {#if (app.showLeftSidebar || sidebarPeek) && app.widthClass !== 'narrow'}
    {#if app.showLeftSidebar}
    <aside
      class="sidebar"
      style="width: {treeWidth}px;"
      bind:this={sidebarEl}
      tabindex="-1"
    >
      {@render pageList()}
    </aside>

    <!-- Resize Handle -->
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="resize-handle"
      onmousedown={startSidebarResize}
      role="separator"
      aria-orientation="vertical"
    ></div>
    {:else}
    <!-- The peeked copy of the tree slides in over the page (spec
         `sidebar-navigation`, "The hidden sidebar comes back at the left
         edge"): quick and solid, no fade that would show the page through. -->
    <aside
      class="sidebar peek"
      style="width: {peekWidth}px;"
      transition:fly={{ x: -peekWidth, duration: 150, opacity: 1 }}
      bind:this={sidebarEl}
      tabindex="-1"
      onmouseleave={() => (sidebarPeek = false)}
    >
      {@render pageList()}
    </aside>
    {/if}
  {/if}

  <!-- Main content -->
  <main 
    class="main-area"
    bind:this={mainEl}
    tabindex="-1"
  >
    {#if app.loading}
      <div class="loading-overlay">
        <div class="loading-spinner"></div>
        <p>{app.loadingMessage || 'Loading…'}</p>
      </div>
    {:else}
      {@render children()}
    {/if}
  </main>

  <PanelOverlay />
</div>

<!-- ── Modals ──────────────────────────────────────────────────────────────── -->

{#if app.showSearch}
  <GlobalSearch onClose={() => app.showSearch = false} />
{/if}

{#if app.renameUuid}
  <RenamePageDialog onClose={() => app.renameUuid = null} />
{/if}

<!-- Rendered here, not in the tree, so it shows whatever the layout or tree
     visibility (narrow page menu, Del hotkey with the tree hidden). -->
{#if app.confirmDeleteUuid}
  <DeletePageDialog />
{/if}
{#if app.renameViewUuid}
  {@const uuid = app.renameViewUuid}
  <RenameObjectDialog
    current={app.views.find((v) => v.uuid === uuid)?.title ?? ''}
    heading="Rename View"
    icon={ListTree}
    testid="rename-view"
    onRename={(title) => renameView(uuid, title)}
    onClose={() => app.renameViewUuid = null}
  />
{/if}
{#if app.renameObjectUuid}
  {@const uuid = app.renameObjectUuid}
  {@const entry = treeEntries().find((o) => o.uuid === uuid)}
  {@const object = { uuid, title: entry?.title ?? '', objectType: entry?.objectType, file: app.treeObjects?.find((o) => o.uuid === uuid)?.file ?? null }}
  <RenameObjectDialog
    current={object.title}
    heading="Rename {rowTypeLabel(object)}"
    icon={rowIcon(object)}
    testid="rename-object"
    onRename={(title) => renameObject(uuid, title)}
    onClose={() => app.renameObjectUuid = null}
  />
{/if}
{#if app.confirmDeleteViewUuid}
  <DeleteViewDialog />
{/if}
<!-- "Discard" on a temporary object (spec `temporary-objects`): it has no trash. -->
{#if app.confirmDiscardTemporary}
  {@const uuid = app.confirmDiscardTemporary}
  <ConfirmationDialog
    title={TEMPORARY_TEXT.discardTitle}
    message={TEMPORARY_TEXT.discardMessage(app.temporary.find((t) => t.uuid === uuid)?.title ?? uuid)}
    confirmLabel={TEMPORARY_TEXT.discard}
    confirmTestid="temporary-discard-confirm"
    cancelTestid="temporary-discard-cancel"
    onClose={() => (app.confirmDiscardTemporary = null)}
    onConfirm={() => {
      // Read before the dialog closes: `uuid` follows `confirmDiscardTemporary`.
      const target = uuid;
      app.confirmDiscardTemporary = null;
      return discardTemporary(target);
    }}
  />
{/if}
<VaultRemoveDialog />

<!-- An old-layout vault asks to be migrated before it opens. -->
{#if app.migration}
  <MigrationDialog />
{/if}

<!-- An empty submodule of a code project asks to be fetched before it opens. -->
{#if app.notFetched}
  <NotFetchedDialog />
{/if}

<!-- A vault folder without `.cerbo` is renamed before it opens (spec `vault-folder-name`). -->
{#if app.folderRename}
  <FolderRenameDialog />
{/if}

{#if app.moveUuid}
  <MovePageDialog onClose={() => app.moveUuid = null} />
{/if}

{#if app.renameFolderPath !== null}
  <RenameFolderDialog onClose={() => app.renameFolderPath = null} />
{/if}

{#if app.showNewFolder}
  <NewFolderDialog onClose={() => { app.showNewFolder = false; app.newFolderPath = ''; }} />
{/if}

{#if app.showImportVault}
  <ImportVaultDialog onClose={() => app.showImportVault = false} />
{/if}

<SelectionMenu />
{#if AGENT_CONTEXT_AVAILABLE}
  <SelectionBubble />
  <CommentDialog />
{/if}

{#if app.showHelp}
  <KeyboardHelp onClose={() => app.showHelp = false} />
{/if}

{#if app.showSparqlConsole}
  <SparqlConsole onClose={() => app.showSparqlConsole = false} />
{/if}

{#if app.showGitCredentials}
  <GitCredentialsDialog onClose={() => app.showGitCredentials = false} />
{/if}

{#if app.showCloneVault}
  <CloneVaultDialog onClose={() => app.showCloneVault = false} />
{/if}

{#if app.showNewVault}
  <NewVaultDialog onClose={() => app.showNewVault = false} />
{/if}

{#if app.showCommitDialog}
  <CommitDialog onClose={() => app.showCommitDialog = false} />
{/if}

{#if app.showAbout}
  <AboutDialog onClose={() => app.showAbout = false} />
{/if}

<ZoomViewer />

{#if app.showVaultInfo}
  <VaultInfoDialog onClose={() => app.showVaultInfo = false} />
{/if}

{#if syncState.conflictsVault}
  <SyncConflictsDialog />
{/if}

{#if authState.question}
  <GitSignInDialog />
{/if}

{#if sshState.passphrase || sshState.host}
  <SshQuestionDialog />
{/if}

{#if app.showGitIdentity}
  <GitIdentityDialog />
{/if}

<RemoteChangesNotice />

{#if app.showVaultSelector}
  <div class="modal-backdrop" onclick={() => (app.showVaultSelector = false)} role="presentation">
    <div bind:this={vaultSelectorEl} class="vault-selector-modal" onkeydown={handleVaultSelectorKeydown} onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" tabindex="-1" transition:fade={{ duration: 150 }}>
      <header class="modal-header">
        <h2>Switch Vault</h2>
        <button class="close-btn" onclick={() => (app.showVaultSelector = false)} title={IS_MOBILE ? 'Close' : 'Close (Esc)'} aria-label="Close">{#if IS_MOBILE}<X size={18} />{:else}<kbd class="close-kbd">Esc</kbd>{/if}</button>
      </header>

      <div class="vault-selector-body">
        {#each app.vaults as item (item.id)}
          {@const path = splitVaultPath(item.path)}
          {@const missing = app.missingVaultIds.includes(item.id)}
          <div class="vault-row" data-testid="vault-row" data-vault-id={item.id} class:missing>
          <button class="vault-item" class:selected={item.id === app.vaults[selectedVaultIndex]?.id} onclick={() => selectVault(item.id)} title={missing ? `Folder missing: ${item.path}` : item.path}>
            <img src={cerboIcon} alt="" width="18" height="18" class="vault-icon" />
            <span class="vault-item-name">{item.name}</span>
            <!-- Middle truncation: the head shrinks with an ellipsis, the tail
                 (vault folder name) stays visible. -->
            <span class="vault-item-path" data-path={item.path}><span class="vault-item-path-head">{path.head}</span><span class="vault-item-path-tail">{path.tail}</span></span>
            {#if missing}
              <span class="vault-item-missing" data-testid="vault-missing">folder missing</span>
            {:else if item.id === app.activeVaultId}
              <span class="vault-item-check">✓</span>
            {/if}
          </button>
          <!-- Always shown, not on hover: phones have none. -->
          <button
            class="vault-remove"
            onclick={() => askRemoveVaults([item.id], { fromSelector: true })}
            title="Remove {item.name} from the list (files stay)"
            aria-label="Remove {item.name} from the list"
            data-testid="vault-remove"
          >
            <X size={16} />
          </button>
          </div>
        {/each}

        {#if app.vaults.length === 0}
          <p class="empty-hint">No vaults yet.</p>
        {/if}
      </div>

      <footer class="vault-selector-footer">
        <button class="add-vault-btn" onclick={() => { closeAllDialogs(); app.showNewVault = true; }} disabled={app.loading} data-testid="vault-selector-new">
          <FolderPlus size={16} />
          <span>New vault</span>
        </button>
        {#if IS_MOBILE}
          <!-- A phone adds an existing vault by cloning it: it has no folders to pick. -->
          <button class="add-vault-btn secondary" onclick={() => { closeAllDialogs(); app.showCloneVault = true; }} disabled={app.loading} data-testid="vault-selector-clone">
            <GitBranch size={16} />
            <span>Add vault from git</span>
          </button>
        {:else}
          <button class="add-vault-btn secondary" onclick={async () => { app.showVaultSelector = false; await quickAddVault(); }} disabled={app.loading}>
            <Plus size={16} />
            <span>{app.loading ? 'Adding…' : 'Add vault'}</span>
          </button>
        {/if}
        {#if app.missingVaultIds.length > 0}
          <button
            class="add-vault-btn secondary"
            onclick={() => askRemoveVaults(app.missingVaultIds, { missing: true, fromSelector: true })}
            title="Remove every vault whose folder no longer exists"
            data-testid="vault-selector-remove-missing"
          >
            <FolderX size={16} />
            <span>Remove missing ({app.missingVaultIds.length})</span>
          </button>
        {/if}
        {#if app.activeVaultId && !IS_MOBILE}
          <!-- The open vault's folder: in storage it is hidden and named by id (design D6). -->
          <button class="add-vault-btn secondary" onclick={() => { app.showVaultSelector = false; void showVaultFolder(); }} title="Open the vault's folder in the file manager" data-testid="vault-selector-show-folder">
            <FolderOpen size={16} />
            <span>Show folder</span>
          </button>
        {/if}
      </footer>
    </div>
  </div>
{/if}

{#if app.showExitPrompt}
  <ExitConfirmation onClose={() => app.showExitPrompt = false} />
{/if}

<!-- ── Error toast ─────────────────────────────────────────────────────────── -->
{#if app.error}
  <div class="error-toast" role="alert">
    <span>{app.error}</span>
    <button class="toast-close" onclick={() => (app.error = null)}>Dismiss</button>
  </div>
{/if}

<style>
  .app-shell {
    position: relative;
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .sidebar {
    background: var(--sidebar-bg);
    border-right: none; /* Resize handle handles the divider */
    display: flex;
    flex-direction: column;
    overflow: hidden;
    height: 100%;
  }

  /* The revealed-while-hidden sidebar floats over the editor: it is out of
     flow, so the page keeps its width and does not reflow. */
  .sidebar.peek {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    /* Not `.sidebar`'s `height: 100%`: with top and bottom set, the panel
       stretches to the shell's full height in every engine — a percentage
       height resolved short of it, leaving a gap at the bottom that showed
       the page under the panel. */
    height: auto;
    z-index: 70;
    border-right: 1px solid var(--border);
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.2);
    /* Own compositor layer for the slide, and no layout leaking out of it. */
    will-change: transform;
    contain: layout paint;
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

  .is-resizing {
    cursor: col-resize;
    user-select: none;
  }

  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0,0,0,0.4);
    backdrop-filter: blur(2px);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 20vh;
    z-index: 1000;
  }

  .vault-selector-modal {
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

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 1rem 1.25rem;
    border-bottom: 1px solid var(--border);
  }

  .modal-header h2 {
    margin: 0;
    font-size: 1.1rem;
    font-weight: 600;
  }

  .close-btn {
    background: none;
    border: none;
    cursor: pointer;
    color: var(--muted-foreground);
    padding: 0.25rem;
    border-radius: var(--radius);
  }

  .close-btn:hover {
    background: var(--accent-hover);
    color: var(--fg);
  }

  /* "Esc" instead of a ✕: the toolbar's quit button is the only ✕ in the
     window (spec `desktop-window-chrome`, "Close button inside the app"). */
  .close-kbd {
    font-family: inherit;
    font-size: 0.7rem;
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--border);
    border-radius: 0.25rem;
  }

  .vault-selector-body {
    padding: 0.5rem;
    max-height: 50vh;
    overflow-y: auto;
  }

  /* Cerbo app icon (src/favicon.svg) as the vault glyph; it carries its own
     dark rounded background, so it reads on both themes. */
  .vault-icon {
    flex-shrink: 0;
    display: block;
  }

  .vault-item {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    padding: 0.6rem 0.75rem;
    border: none;
    background: transparent;
    border-radius: var(--radius);
    cursor: pointer;
    text-align: left;
    color: var(--fg);
    transition: all 0.1s;
  }

  .vault-item:hover {
    background: var(--accent-hover);
  }

  .vault-item.selected {
    background: var(--highlight);
    color: var(--highlight-fg);
  }

  .vault-row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }

  .vault-row .vault-item {
    flex: 1 1 auto;
    min-width: 0;
  }

  .vault-row.missing .vault-item-name {
    color: var(--muted-foreground);
    text-decoration: line-through;
  }

  .vault-item-missing {
    flex-shrink: 0;
    font-size: 0.75rem;
    color: #b45309;
  }

  /* A finger-sized target (spec "touch targets"); muted until pointed at. */
  .vault-remove {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted-foreground);
    cursor: pointer;
  }

  .vault-remove:hover {
    background: var(--accent-hover);
    color: #dc2626;
  }

  .vault-item-check {
    color: inherit;
    flex-shrink: 0;
  }

  .vault-item-name {
    flex: 0 1 auto;
    max-width: 50%;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .vault-item-path {
    flex: 1 1 0;
    display: flex;
    min-width: 0;
    font-size: 0.8rem;
    color: var(--muted-foreground);
    white-space: nowrap;
  }

  .vault-item.selected .vault-item-path {
    color: inherit;
    opacity: 0.75;
  }

  .vault-item-path-head {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .vault-item-path-tail {
    flex-shrink: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .vault-selector-footer {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.75rem;
    border-top: 1px solid var(--border);
    background: var(--sidebar-bg);
  }

  .add-vault-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    width: 100%;
    padding: 0.5rem 1rem;
    background: var(--primary);
    color: #fff;
    border: none;
    border-radius: var(--radius);
    cursor: pointer;
    font-size: 0.8125rem;
    font-weight: 600;
    white-space: nowrap;
    transition: background 0.15s, transform 0.1s;
    box-shadow: 0 1px 2px rgba(0,0,0,0.1);
  }

  .add-vault-btn:hover {
    background: var(--primary-hover);
  }

  .vault-selector-footer .add-vault-btn {
    flex: 1 1 8rem;
    width: auto;
  }

  .add-vault-btn.secondary {
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
  }

  .add-vault-btn.secondary:hover {
    background: var(--sidebar-bg);
  }

  .add-vault-btn:active {
    transform: translateY(1px);
  }

  .page-list-wrap {
    flex: 1;
    overflow-y: auto;
    min-height: 0;
  }

  .no-vault {
    padding: 1.5rem 1rem;
    text-align: center;
    color: var(--muted-foreground);
    font-size: 0.875rem;
  }

  .no-vault p {
    margin: 0 0 0.75rem;
  }

  .no-vault .primary-btn {
    padding: 0.5rem 1.25rem;
    background: var(--primary);
    color: #fff;
    border: none;
    border-radius: var(--radius);
    cursor: pointer;
    font-size: 0.875rem;
    font-weight: 600;
    transition: background 0.15s, transform 0.1s;
    box-shadow: 0 1px 2px rgba(0,0,0,0.05);
  }

  .no-vault .primary-btn:hover {
    background: var(--primary-hover);
  }

  .no-vault .primary-btn:active {
    transform: translateY(1px);
  }

  .main-area {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg);
  }

  .loading-overlay {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1rem;
    color: var(--muted-foreground);
  }

  .loading-spinner {
    width: 2rem;
    height: 2rem;
    border: 3px solid var(--border);
    border-top-color: var(--primary);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .error-toast {
    position: fixed;
    bottom: 1.5rem;
    right: 1.5rem;
    background: #ef4444;
    color: #fff;
    padding: 0.6rem 1rem;
    border-radius: var(--radius);
    display: flex;
    align-items: center;
    gap: 0.75rem;
    box-shadow: 0 4px 12px rgba(0,0,0,0.2);
    font-size: 0.875rem;
    z-index: 200;
    max-width: 28rem;
  }

  .toast-close {
    background: none;
    border: none;
    color: #fff;
    cursor: pointer;
    font-size: 0.75rem;
    line-height: 1;
    padding: 0;
    flex-shrink: 0;
    text-decoration: underline;
  }
</style>
