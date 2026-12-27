/**
 * Binds the action registry (`actions.ts`) to the app store. Every consumer of
 * the registry (hotkeys, toolbar menus, command mode) runs actions with this
 * context, so a menu entry does exactly what its hotkey does.
 */

import { mode, setMode } from 'mode-watcher';
import type { ActionContext } from './actions';
import { insertionFor } from './link-picker';
import { clampZoom } from './zoom';
import { applyZoom } from './zoom-host';
import {
  app,
  askRemoveVaults,
  closeAllDialogs,
  customActiveView,
  goBack,
  newPage,
  goForward,
  isPanelShown,
  openNextPage,
  openPrevPage,
  openSearch,
  quickAddVault,
  showVaultFolder,
  triggerImportVault,
  revealPage,
  saveUiSettings,
  setError,
  showPanelNow,
  toggleEditorMode,
  toggleLeftSidebar,
  toggleRightSidebar,
  triggerDelete,
  triggerMove,
  triggerNewFolder,
  triggerRename,
  triggerDeleteView,
  triggerRenameView,
  useRightPanelTab,
  panelSubject,
  shownRightPanelTab,
} from './stores.svelte';
import { kindById } from './object-kinds/registry.js';
import { viewerById } from './viewers/registry.js';
import { gitState } from './git.svelte';
import { runSync } from './git-sync.svelte';

const DIALOG_FLAGS = {
  search: 'showSearch',
  vaultSelector: 'showVaultSelector',
  help: 'showHelp',
  sparqlConsole: 'showSparqlConsole',
  gitCredentials: 'showGitCredentials',
  gitIdentity: 'showGitIdentity',
  cloneVault: 'showCloneVault',
  newVault: 'showNewVault',
  commit: 'showCommitDialog',
  about: 'showAbout',
  vaultInfo: 'showVaultInfo',
} as const;

/** The live app as an `ActionContext`: state getters read the store on each access. */
export const appActions: ActionContext = {
  get hasVault() {
    return app.vaults.some((v) => v.id === app.activeVaultId);
  },
  get currentUuid() {
    return app.currentUuid;
  },
  get theme() {
    return mode.current === 'dark' ? 'dark' : 'light';
  },
  get editorTab() {
    return app.editorTab;
  },
  // Shown in the current layout, docked or as an overlay
  // (spec `desktop-responsive-layout`), so labels and pressed states match the screen.
  get showLeftSidebar() {
    return isPanelShown('tree');
  },
  get showRightSidebar() {
    return isPanelShown('right');
  },
  get rightPanelTab() {
    return shownRightPanelTab();
  },
  get rightPanels() {
    return panelSubject()?.panels ?? [];
  },
  get canGoBack() {
    return app.historyIndex > 0;
  },
  get canGoForward() {
    return app.historyIndex < app.history.length - 1;
  },
  get zoom() {
    return app.zoom;
  },
  get gitBacked() {
    return gitState.status !== null && gitState.vaultId === app.activeVaultId;
  },
  get customView() {
    return customActiveView() !== null;
  },
  get modeAvailable() {
    if (app.viewer) return viewerById(app.viewer.viewer)?.editable === true;
    return app.currentUuid !== null;
  },

  toggleDialog(dialog) {
    const flag = DIALOG_FLAGS[dialog];
    const next = !app[flag];
    closeAllDialogs();
    app[flag] = next;
  },
  openSearch(prefill) {
    openSearch(prefill);
  },
  toggleSearch(prefill) {
    if (app.showSearch) closeAllDialogs();
    else openSearch(prefill);
  },
  addVault() {
    closeAllDialogs();
    void quickAddVault();
  },
  showVaultFolder() {
    closeAllDialogs();
    void showVaultFolder();
  },
  removeVault() {
    if (app.activeVaultId) askRemoveVaults([app.activeVaultId]);
  },
  importVault() {
    triggerImportVault();
  },
  toggleLeftSidebar,
  toggleRightSidebar,
  useRightPanelTab,
  toggleEditorMode,
  setTheme(theme) {
    app.theme = theme;
    setMode(theme);
    void saveUiSettings();
  },
  goBack() {
    void goBack();
  },
  goForward() {
    void goForward();
  },
  nextPage() {
    void openNextPage();
  },
  prevPage() {
    void openPrevPage();
  },
  newPage() {
    void newPage();
  },
  renamePage() {
    triggerRename();
  },
  movePage() {
    triggerMove();
  },
  deletePage() {
    triggerDelete();
  },
  copyPageLink() {
    const page = app.pages.find((p) => p.uuid === app.currentUuid);
    if (!page) return;
    // The same Markdown link the `[` link picker inserts.
    navigator.clipboard.writeText(insertionFor('link', page)).catch((e) => setError(`Copy link failed: ${e}`));
  },
  revealPage() {
    if (!app.currentUuid) return;
    showPanelNow('tree');
    revealPage(app.currentUuid);
  },
  newFolder() {
    triggerNewFolder();
  },
  newObject(kindId) {
    const kind = kindById(kindId);
    if (!kind?.create) return;
    kind.create().catch((e) => setError(String(e)));
  },
  renameView() {
    triggerRenameView();
  },
  deleteView() {
    triggerDeleteView();
  },
  setZoom(zoom) {
    const next = clampZoom(zoom);
    if (next === app.zoom) return;
    app.zoom = next;
    void applyZoom(next);
    void saveUiSettings();
  },
  syncVault() {
    closeAllDialogs();
    if (app.activeVaultId) void runSync(app.activeVaultId);
  },
  quit() {
    closeAllDialogs();
    app.showExitPrompt = true;
  },
};
