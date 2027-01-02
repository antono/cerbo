/**
 * Cerbo app state — Svelte 5 reactive store.
 *
 * Central hub for vault, page, and UI state.
 * All Tauri commands are invoked from here, keeping components thin.
 */

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { homeDir } from '@tauri-apps/api/path';
import { backlinksFailure, type BacklinksStatus } from './backlinks';
import { parseRightPanel, shownTab, tabShortcutOutcome, type AgentStatus, type RightPanelId } from './right-panels';
import type { PrefixMap } from './mention-plugin';
import type { SparqlResponse } from './sparql-console';
import {
  enableFailed,
  enableStarted,
  enableSucceeded,
  initialSimilarState,
  isSuperseded,
  progressReceived,
  similarFailed,
  similarLoaded,
  similarRequested,
  type SemanticProgress,
  type SimilarNotesResponse,
  type SimilarState,
} from './similar-notes';
import { serialQueue } from './write-queue';
import { attachmentFileName } from './attachment-drop';
import type { MigrationCheck, MigrationDone } from './vault-migration';
import { fetchedVaultId, notDownloadedText, type FetchedVault, type NotFetched } from './vault-fetch';
import { credentialArgs, sshArgs, withCredentials } from './git-auth';
import { askCredentials, askSsh } from './git-auth.svelte';
import { ensureGitIdentity } from './git-identity.svelte';
import { guideWarningMessage } from './guide-warnings';
import { exitCommit, type ExitCommitOutcome } from './git-commit';
import { openTarget } from './cerbo-open';
import { pageLikeTitles, uuidOfPageLikeTitle } from './page-like';
import { nextStep, pushStep } from './nav-history';
import { currentType, objectTypes, type DiffFile } from './object-types';
import { systemLink } from './system-link';
import { panelSubjectOf, type PanelSubject } from './panel-subject';
import { viewerFor } from './viewers/registry';
import { parseZoom } from './zoom';
import {
  isTemporaryChangedEvent,
  objectsWithTemporary,
  pagesWithTemporary,
  TEMPORARY_TEXT,
  withoutTemporary,
  type TemporaryObject,
  type UnsavedTemporary,
} from './temporary';
// Mobile builds have no folder picker; their vaults live in the app's own storage.
import { IS_MOBILE } from './platform';
import { applyZoom } from './zoom-host';
import { createVaultArgs, type FolderRename, type MoveReport, type PendingMove, type RenameReport } from './vault-storage';
import {
  changeWidthClass,
  dockedWidths,
  panelShown,
  showPanel,
  togglePanel,
  widthClassFor,
  type Overlay,
  type Panel,
  type PanelState,
  type WidthClass,
} from './layout';
import {
  ancestorFolders,
  buildPageTree,
  carryCollapsed,
  EMPTY_LAYOUT,
  entryType,
  flattenVisible,
  pruneCollapsed,
  revealPath,
  steppableUuids,
  type Placement,
  type TreeLayout,
  type TreeNode,
  type TreePage,
  type TreeRow,
} from './page-tree';
import {
  appendObject,
  buildViewTree,
  moveAt,
  removeAt,
  type StoredNode,
  type ViewData,
  type ViewMeta,
  viewIdToShow,
} from './view-tree';


// ── Types (mirror Rust structs) ───────────────────────────────────────────────

export interface Vault {
  id: string;
  name: string;
  path: string;
  lastOpenPage: string | null;
}

interface AppStateFile {
  activeVaultId: string | null;
  vaultStates: Record<string, { lastOpenPage: string | null }>;
}

export interface PageMeta {
  uuid: string;
  title: string;
  /** The page's `cerbo:virtualPath`; null at the root. */
  virtualPath: string | null;
}

export interface BacklinkEntry {
  uuid: string;
  title: string;
  /** `View` for a view that lists the page; else the object's type, `Note` for a note. */
  objectType: string;
}

export interface VaultObject {
  uuid: string;
  title: string;
  /** Serialized from the Rust `object_type` field (camelCase). */
  objectType: string;
  /** Absolute path of an Attachment's file, given by the backend; null otherwise. */
  file?: string | null;
  /**
   * An Attachment whose bytes were never downloaded from the LFS server (its
   * file holds only the pointer): shown as not downloaded, with no file.
   */
  notDownloaded?: boolean;
}

/** An object as `object_list` gives it. */
export interface TreeObject {
  uuid: string;
  title: string;
  objectType: string;
  virtualPath: string | null;
  hasPage: boolean;
  file: string | null;
}

export interface VaultsFile {
  vaults: Vault[];
  activeVaultId: string | null;
}

export interface UiSettings {
  theme: ThemeMode | null;
  fontSize: number | null;
  sidebarWidth: number | null;
  rightSidebarVisible: boolean | null;
  /** Page tree docked in the wide layout; absent in old files (= shown). */
  leftSidebarVisible?: boolean | null;
  windowBounds: { width: number; height: number } | null;
  lastSparqlQuery: string | null;
  /** Selected right panel tab; absent in old files (= Links). */
  rightPanelTab?: string | null;
  /** Collapsed sidebar folders per vault id; only collapsed ones are listed. */
  collapsedFolders?: Record<string, string[]>;
  /** The sidebar view chosen per vault id; absent = the default view. */
  activeViews?: Record<string, string>;
  /** Interface zoom factor (1 = 100%); absent in old files (= 100%). */
  zoom?: number | null;
}

export type ThemeMode = 'light' | 'dark' | 'system';

// ── State ─────────────────────────────────────────────────────────────────────

export const app = $state({
  vaults: [] as Vault[],
  activeVaultId: null as string | null,
  // A vault with the old `.cerbo/` layout that was asked to open: the
  // migration dialog shows instead of it (spec `vault-layout-migration`).
  migration: null as { vaultId: string; check: MigrationCheck } | null,
  // A registered vault whose data is not fetched (an empty submodule of a
  // code project): the fetch dialog shows instead of it (spec `vault-git`,
  // "Uninitialised submodule").
  notFetched: null as { vaultId: string; check: NotFetched } | null,
  pages: [] as PageMeta[],
  vaultObjects: [] as VaultObject[],
  // Every object of the open vault but views, as the sidebar tree lists them
  // (`object_list`, spec `object-tree`); null until loaded, when the tree
  // falls back to `pages`.
  treeObjects: null as TreeObject[] | null,
  // Object types the tree hides in the open vault (`ui_tree_filter_get`).
  hiddenTypes: ['Attachment', 'Memory'] as string[],
  // The open vault's `prefix → namespace` map for mentions; null until loaded.
  prefixMap: null as PrefixMap | null,
  // The open vault's temporary objects (spec `temporary-objects`), oldest
  // first: made by an agent outside the vault, gone when Cerbo closes. They
  // are also in `pages` and `vaultObjects` so lookups by UUID find them, and
  // never in `treeObjects`.
  temporary: [] as TemporaryObject[],
  // The temporary object whose discard is being confirmed.
  confirmDiscardTemporary: null as string | null,
  // The temporary object being saved to the vault (its buttons wait).
  savingTemporary: null as string | null,
  currentUuid: null as string | null,
  currentContent: '',
  // An object shown by a viewer plugin in place of the page editor (a
  // database, say); null while the page editor shows `currentUuid`.
  viewer: null as { uuid: string; viewer: string } | null,
  // A change to an object shown as a word diff, per text file, in place of
  // its editor or viewer: what the agent changed in one turn or what a commit
  // changed (History's Preview; spec `object-types`). `title` names it in the
  // bar over it. null: no diff.
  diff: null as { uuid: string; title: string; files: DiffFile[] } | null,
  // A vault-wide view in place of the editor or viewer (change
  // `add-vault-history`): the vault history or the trash. Opening any object
  // closes it; a diff opened from the history leaves it set, so "Close diff"
  // comes back to it. null: the open object shows.
  mainView: null as 'history' | 'trash' | null,
  // The commit open in the vault history, kept while a diff covers it.
  historyCommit: null as string | null,
  backlinks: [] as BacklinkEntry[],
  backlinksStatus: 'ready' as BacklinksStatus,
  backlinksMessage: '',
  // Outgoing links of the open page (Links sub-panel), loaded like backlinks.
  outgoingLinks: [] as BacklinkEntry[],
  outgoingStatus: 'ready' as BacklinksStatus,
  outgoingMessage: '',
  // The selected right panel tab, kept in ui.toml (spec `desktop-right-panel`).
  rightPanelTab: 'links' as RightPanelId,
  // The Agent tab's status mark; `add-agent-panel` drives it.
  agentStatus: 'disconnected' as AgentStatus,
  // The open page's text as typed, not yet saved; the Outline reads it. Only
  // trusted while `pageTextUuid` is the open page.
  pageText: '',
  pageTextUuid: null as string | null,
  // Index of the Outline heading holding the top of the editor, -1 for none.
  outlineCurrent: -1,
  attachments: [] as AttachmentInfo[],
  loading: false,
  loadingMessage: '',
  error: null as string | null,

  // History for navigation
  history: [] as string[],
  historyIndex: -1,

  // Layout state
  sidebarWidth: 260,
  backlinksWidth: 280,
  showRightSidebar: true,
  // Page tree docked (spec `desktop-window-toolbar`, "Panel toggles").
  showLeftSidebar: true,
  // Layout for the current window width (spec `desktop-responsive-layout`),
  // set from a ResizeObserver in +layout.svelte.
  widthClass: 'wide' as WidthClass,
  // Window width in px from the layout's ResizeObserver; 0 until measured.
  // Docked panel widths are clamped against it (`dockedWidths`).
  windowWidth: 0,
  // The panel floating over the editor (medium right panel, narrow drawer or
  // sheet). Never persisted; the docked flags above stay as they were.
  overlay: null as Overlay,
  // Folder picked from a toolbar path segment; the tree selects and focuses it.
  revealedFolder: null as string | null,
  // The open page has unsaved edits or a save is running (toolbar dot).
  pageUnsaved: false,

  // UI state
  theme: 'light' as ThemeMode,
  // Interface zoom factor, 1 = 100% (`zoom.ts`, applied by `zoom-host.ts`).
  zoom: 1,
  editorTab: 'preview' as 'write' | 'preview',
  showSearch: false,
  // Text page search opens with; `>` opens it in command mode
  // (spec `command-palette`). Read when search opens.
  searchPrefill: '',
  // Counts openSearch calls. Search that is already showing (command mode
  // running "Search pages") takes the new prefill when this changes.
  searchOpens: 0,
  showExitPrompt: false,
  showVaultSelector: false,
  showHelp: false,
  // Open toolbar menu (page ▾ or ⋯). Shared so `closeAllDialogs` closes it and
  // global hotkeys treat it as a transient element (spec `application-lifecycle`).
  toolbarMenu: null as 'page' | 'more' | 'path' | 'new' | null,
  renameUuid: null as string | null,
  renameTitle: '',
  confirmDeleteUuid: null as string | null,
  // "Remove from list" asks first (VaultRemoveDialog): one vault, or every
  // vault whose folder is gone. `fromSelector` reopens the vault selector after.
  confirmRemoveVault: null as { ids: string[]; missing: boolean; fromSelector: boolean } | null,
  // Registered vaults whose folder is gone, refreshed when the selector opens.
  missingVaultIds: [] as string[],
  // Sidebar tree (spec `desktop-page-tree`): the page being moved and the
  // folder being renamed.
  moveUuid: null as string | null,
  renameFolderPath: null as string | null,
  // The view being renamed and the view whose deletion is being confirmed
  // (spec `object-creation`, "Rename and delete a view").
  renameViewUuid: null as string | null,
  confirmDeleteViewUuid: null as string | null,
  // A tree object without a page (an attachment, a database) being renamed
  // (spec `object-tree`, "Object row actions"); pages use `renameUuid`.
  renameObjectUuid: null as string | null,
  // A page just made by `newPage`: the editor selects its title on open, so
  // typing names it.
  selectTitleUuid: null as string | null,
  // An object just made that opens in a viewer (a database): its header
  // title starts in editing (spec `object-creation`, "Created without a dialog").
  editTitleUuid: null as string | null,
  // Collapsed folders of the open vault; only collapsed ones are stored.
  collapsedFolders: [] as string[],
  // Collapsed folders of every vault, as loaded from ui.toml.
  uiCollapsedFolders: {} as Record<string, string[]>,
  // Views (spec `desktop-view-switcher`): the vault's views, the active one's
  // id (null is the default view "All notes", whose own uuid `view_list` lists
  // first and `setActiveView` turns into null), its resolved tree and stored
  // nodes (what an edit sends back), a load error, and the collapsed folders of
  // the view (not remembered: a view's folders start expanded).
  views: [] as ViewMeta[],
  activeViewId: null as string | null,
  viewData: null as ViewData | null,
  viewNodes: [] as StoredNode[],
  viewError: null as string | null,
  viewCollapsed: [] as string[],
  // The chosen view of every vault, as loaded from ui.toml.
  uiActiveViews: {} as Record<string, string>,
  // The vault's sidebar layout from the "All notes" view (add-sidebar-ordering, tree-layout-as-view):
  // pinned folders and the order of each folder's children.
  layout: EMPTY_LAYOUT as TreeLayout,
  // New Folder dialog: open flag and the prefilled path.
  showNewFolder: false,
  newFolderPath: '',
  showImportVault: false,
  showSparqlConsole: false,
  // Git credentials settings (spec `vault-git-credentials`).
  showGitCredentials: false,
  // Commit identity: the name and email commits are made with (git-identity.svelte.ts).
  showGitIdentity: false,
  // "Add vault from git" (spec `vault-git`, "Add a vault by cloning").
  showCloneVault: false,
  // "New vault" (spec `vault-storage`, "Create a vault in storage").
  showNewVault: false,
  // The required rename of a vault folder that lacks `.cerbo` (spec
  // `vault-folder-name`, "Required rename in the desktop app"), asked before
  // the vault opens.
  folderRename: null as FolderRename | null,
  pendingMove: null as PendingMove | null,
  pendingMoveBusy: false,
  pendingMoveError: null as string | null,
  // The Commit dialog of a git-backed vault (add-vault-git 9.2).
  showCommitDialog: false,
  // About Cerbo and the Vault info dialog.
  showAbout: false,
  showVaultInfo: false,
  // Last query run in the SPARQL console, kept in ui.toml across restarts.
  lastSparqlQuery: null as string | null,
  // The "Similar notes" sidebar section; see similar-notes.ts.
  similar: { ...initialSimilarState } as SimilarState,
});

export async function loadUiSettings(): Promise<void> {
  try {
    const res = await invoke<UiSettings>('ui_settings_load');
    if (res.theme) app.theme = res.theme;
    if (typeof res.fontSize === 'number') {
      // TODO: apply font size in editor UI when settings are exposed.
    }
    if (typeof res.sidebarWidth === 'number') {
      app.sidebarWidth = res.sidebarWidth;
    }
    if (typeof res.rightSidebarVisible === 'boolean') {
      app.showRightSidebar = res.rightSidebarVisible;
    }
    if (typeof res.leftSidebarVisible === 'boolean') {
      app.showLeftSidebar = res.leftSidebarVisible;
    }
    if (typeof res.lastSparqlQuery === 'string') {
      app.lastSparqlQuery = res.lastSparqlQuery;
    }
    app.rightPanelTab = parseRightPanel(res.rightPanelTab);
    app.uiCollapsedFolders = res.collapsedFolders ?? {};
    app.uiActiveViews = res.activeViews ?? {};
    app.zoom = parseZoom(res.zoom);
    if (app.zoom !== 1) void applyZoom(app.zoom);
    // `windowBounds` is applied by the desktop layer when the window opens
    // and saved by `app_exit`; the frontend never sends it (null keeps it).
  } catch (e) {
    setError(String(e));
  }
}

export async function saveUiSettings(): Promise<void> {
  try {
    await invoke('ui_settings_save', {
      theme: app.theme,
      fontSize: null,
      sidebarWidth: app.sidebarWidth,
      rightSidebarVisible: app.showRightSidebar,
      leftSidebarVisible: app.showLeftSidebar,
      windowBounds: null, // kept: `app_exit` saves the window size
      lastSparqlQuery: app.lastSparqlQuery,
      rightPanelTab: app.rightPanelTab,
      zoom: app.zoom,
    });
  } catch (e) {
    console.error('Failed to save UI settings:', e);
  }
}

/**
 * Closes all transient UI elements (modals, forms, switchers).
 * Use this before opening a new one to prevent interference.
 */
export function closeAllDialogs() {
  app.showSearch = false;
  app.searchPrefill = '';
  app.showExitPrompt = false;
  app.showVaultSelector = false;
  app.showHelp = false;
  app.toolbarMenu = null;
  app.renameUuid = null;
  app.renameTitle = '';
  app.confirmDeleteUuid = null;
  app.confirmDiscardTemporary = null;
  app.confirmRemoveVault = null;
  app.showSparqlConsole = false;
  app.showGitCredentials = false;
  app.showGitIdentity = false;
  app.showCloneVault = false;
  app.showNewVault = false;
  app.showCommitDialog = false;
  app.showAbout = false;
  app.showVaultInfo = false;
  app.moveUuid = null;
  app.renameFolderPath = null;
  app.renameViewUuid = null;
  app.confirmDeleteViewUuid = null;
  app.renameObjectUuid = null;
  app.showNewFolder = false;
  app.newFolderPath = '';
  app.showImportVault = false;
}

// ── Panels and editor mode ────────────────────────────────────────────────────

function panelState(): PanelState {
  return {
    widthClass: app.widthClass,
    showLeft: app.showLeftSidebar,
    showRight: app.showRightSidebar,
    overlay: app.overlay,
  };
}

function applyPanelState(next: { state: PanelState; persist: boolean }): void {
  app.showLeftSidebar = next.state.showLeft;
  app.showRightSidebar = next.state.showRight;
  app.overlay = next.state.overlay;
  if (next.persist) void saveUiSettings();
}

/** Whether `panel` is on screen in the current layout, docked or floating. */
/** What the right panel is about: the object in the viewer, else the open page; null with neither. */
/** The type of object `uuid` of the open vault (`Note`, `Database`, …); '' when unknown. */
export function objectTypeOf(uuid: string): string {
  const object = app.vaultObjects.find((o) => o.uuid === uuid);
  if (object) return currentType(object.objectType);
  return app.pages.some((p) => p.uuid === uuid) ? 'Note' : '';
}

export function panelSubject(): PanelSubject | null {
  return panelSubjectOf({
    viewer: app.viewer,
    currentUuid: app.currentUuid,
    pages: app.pages,
    objects: app.vaultObjects,
  });
}

/** The right panel tab drawn as selected for the open object (`shownTab`). */
export function shownRightPanelTab(): RightPanelId {
  return shownTab(app.rightPanelTab, panelSubject()?.panels ?? []);
}

export function isPanelShown(panel: Panel): boolean {
  return panelShown(panel, panelState());
}

/**
 * Use the page tree's toggle: a docked tree shows or hides and is remembered
 * across restarts; in the narrow layout the drawer opens or closes instead.
 */
export function toggleLeftSidebar(): void {
  applyPanelState(togglePanel('tree', panelState()));
}

/**
 * Use the right panel's toggle: docked in the wide layout (remembered), an
 * overlay in the medium and narrow layouts (not remembered).
 */
export function toggleRightSidebar(): void {
  applyPanelState(togglePanel('right', panelState()));
}

/** Select a right panel tab and remember it. The page does not matter: it stays across pages. */
export function selectRightPanelTab(id: RightPanelId): void {
  if (app.rightPanelTab === id) return;
  app.rightPanelTab = id;
  void saveUiSettings();
}

/**
 * A tab's hotkey or command (spec "Tab hotkeys and commands"): show the right
 * panel with the tab selected; select the tab in a shown panel; or hide the
 * panel when that tab is already the selected one.
 */
export function useRightPanelTab(id: RightPanelId): void {
  const outcome = tabShortcutOutcome(id, { panelShown: isPanelShown('right'), selected: shownRightPanelTab() });
  if (outcome === 'hide') {
    toggleRightSidebar();
    return;
  }
  selectRightPanelTab(id);
  if (outcome === 'show') showPanelNow('right');
}

/** Make `panel` visible in the current layout, if it is not already. */
export function showPanelNow(panel: Panel): void {
  applyPanelState(showPanel(panel, panelState()));
}

/** Close the floating panel, if one is open (`Esc`, outside click). */
export function closeOverlay(): void {
  app.overlay = null;
}

/** Follow the window width; crossing a boundary closes any overlay. */
/**
 * The widths the docked tree and right panel are drawn at: the stored widths,
 * clamped so the editor keeps 360px in the current window (spec "Editor keeps
 * its width"). 0 for a panel that is not docked. Stored widths are untouched.
 */
export function dockedPanelWidths(): { tree: number; right: number } {
  const tree = app.showLeftSidebar && app.widthClass !== 'narrow' ? app.sidebarWidth : 0;
  const right = app.showRightSidebar && app.widthClass === 'wide' && panelSubject() ? app.backlinksWidth : 0;
  return dockedWidths(app.windowWidth, tree, right);
}

export function setWindowWidth(width: number): void {
  app.windowWidth = width;
  const next = changeWidthClass(widthClassFor(width), panelState());
  if (next.widthClass !== app.widthClass) {
    app.widthClass = next.widthClass;
    app.overlay = next.overlay;
  }
}

// The page editor registers how it switches mode, so it can store the caret
// before the write view goes away. Without an editor the tab flips directly.
let editorModeToggle: (() => void) | null = null;

export function onEditorModeToggle(toggle: () => void): () => void {
  editorModeToggle = toggle;
  return () => {
    if (editorModeToggle === toggle) editorModeToggle = null;
  };
}

/** Switch the open page between edit and preview (`Ctrl+E`, toolbar toggle). */
export function toggleEditorMode(): void {
  if (!app.currentUuid && !app.viewer) return;
  if (editorModeToggle) editorModeToggle();
  else app.editorTab = app.editorTab === 'write' ? 'preview' : 'write';
}

/** Open page search, optionally with text already typed (`>` = commands). */
export function openSearch(prefill = ''): void {
  closeAllDialogs();
  app.searchPrefill = prefill;
  app.searchOpens += 1;
  app.showSearch = true;
}

// ── Computed helpers ──────────────────────────────────────────────────────────

export function activeVault(): Vault | undefined {
  return app.vaults.find((v) => v.id === app.activeVaultId);
}

export function pageUuids(): string[] {
  return app.pages.map((p) => p.uuid);
}

export function pageTitles(): string[] {
  // Wikilinks: a vault page does not link to a temporary object. Memories live
  // in the object list, not in `page_list`, but have a `page.md` (spec `agent-memory`).
  return pageLikeTitles(vaultOnlyPages(), vaultOnlyObjects());
}

/** UUID of the vault's Note or Memory with `title`, for wikilinks. */
export function pageLikeUuid(title: string): string | undefined {
  return uuidOfPageLikeTitle(title, vaultOnlyPages(), vaultOnlyObjects());
}

// ── Commands ──────────────────────────────────────────────────────────────────

// Run before the open page is left without the editor seeing a page change
// first (vault switch, quit), so it can store where editing ended. The page
// editor registers one; a failing hook never blocks leaving.
const editorLeaveHooks = new Set<() => Promise<void> | void>();

export function onEditorLeave(hook: () => Promise<void> | void): () => void {
  editorLeaveHooks.add(hook);
  return () => editorLeaveHooks.delete(hook);
}

/**
 * An editor says whether it holds changes that are not saved. The native
 * desktop shows it and does not close such an object; here nobody asks.
 */
export function reportUnsaved(_uuid: string, _unsaved: boolean): void {}

export async function runEditorLeaveHooks(): Promise<void> {
  await Promise.allSettled([...editorLeaveHooks].map(async (hook) => hook()));
}

/**
 * The one exit path of `Ctrl+Q` and the close button, after the person
 * confirmed: finish pending saves, keep the UI settings, commit the open
 * git-backed vault's uncommitted changes (`Cerbo-Trigger: exit`, spec
 * `application-lifecycle`), then exit. When that commit fails, nothing exits:
 * the answer says why, and the exit prompt offers "Quit anyway" or "Cancel".
 */
export async function quitApp(): Promise<ExitCommitOutcome> {
  let outcome: ExitCommitOutcome = { ok: true, committed: false };
  try {
    await runEditorLeaveHooks();
    await saveUiSettings();
    outcome = await exitCommit(invoke, app.activeVaultId);
    if (!outcome.ok) return outcome;
  } catch (e) {
    console.error('Failed to prepare quitting:', e);
  }
  await exitNow();
  return outcome;
}

/** End the app now (window size kept by `app_exit`), committing nothing. */
export async function exitNow(): Promise<void> {
  try {
    await invoke('app_exit');
  } catch (e) {
    console.error('Failed to quit app:', e);
    // Last resort
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().destroy();
  }
}

export async function loadVaults(): Promise<void> {
  try {
    const res = await invoke<VaultsFile>('vault_list');
    app.vaults = res.vaults;

    const state = await invoke<AppStateFile>('state_load');
    for (const vault of app.vaults) {
      vault.lastOpenPage = state.vaultStates[vault.id]?.lastOpenPage ?? null;
    }

    app.activeVaultId = state.activeVaultId ?? res.activeVaultId;

    // Fallback if activeVaultId is invalid
    if (app.activeVaultId && !app.vaults.find((v) => v.id === app.activeVaultId)) {
      app.activeVaultId = null;
    }
    if (!app.activeVaultId && app.vaults.length > 0) {
      app.activeVaultId = app.vaults[0].id;
    }
  } catch (e) {
    setError(String(e));
  }
}

export async function openVault(vaultId: string): Promise<void> {
  await runEditorLeaveHooks();
  app.loading = true;
  app.loadingMessage = 'Opening vault…';
  app.error = null;
  try {
    // An old-layout vault is not opened: the migration dialog asks first,
    // before any page shows.
    const migration = await invoke<MigrationCheck | null>('vault_migration_check', { vaultId });
    if (migration) {
      app.migration = { vaultId, check: migration };
      return;
    }
    // An empty submodule of a code project is not opened: the fetch dialog
    // says its data is not fetched and offers to fetch it.
    const notFetched = await invoke<NotFetched | null>('vault_fetch_check', { vaultId });
    if (notFetched) {
      app.notFetched = { vaultId, check: notFetched };
      return;
    }
    // A vault folder without `.cerbo` is not opened: the rename dialog asks
    // to rename it first (spec `vault-folder-name`).
    const rename = await invoke<FolderRename | null>('vault_folder_check', { vaultId });
    if (rename) {
      app.folderRename = rename;
      return;
    }
    await invoke('vault_open', { vaultId: vaultId });
    app.activeVaultId = vaultId;
    await invoke('vault_set_active', { id: vaultId });
    await loadHiddenTypes(vaultId);
    // Another vault's temporary objects stay in their store; this vault's are
    // listed before its pages, so the first lookup finds them.
    app.temporary = [];
    vaultPages = [];
    vaultObjectsOnly = [];
    await loadPages();
    app.collapsedFolders = pruneCollapsed(app.uiCollapsedFolders[vaultId] ?? [], treeEntries(), app.layout);
    await restoreActiveView(vaultId);
    await loadVaultObjects();
    // Before the first page renders, so mentions resolve on first paint.
    await loadPrefixMap();

    const vault = activeVault();
    if (!vault) return;

    // Create Index page if vault is completely empty
    if (vaultPages.length === 0) {
      await createPage('Index');
      return;
    }

    // Restore last-open page
    const last = vault.lastOpenPage;
    if (last && vaultPages.find((p) => p.uuid === last)) {
      await openPage(last);
    } else if (vaultPages.length > 0) {
      const indexPage = vaultPages.find((p) => p.title === 'Index');
      await openPage(indexPage ? indexPage.uuid : vaultPages[0].uuid);
    } else {
      app.currentUuid = null;
      app.viewer = null;
      app.diff = null;
      app.mainView = null;
      app.currentContent = '';
      app.backlinks = [];
      app.outgoingLinks = [];
    }
  } catch (e) {
    setError(String(e));
  } finally {
    app.loading = false;
  }
}

// ── Vault storage (spec `vault-storage`) ─────────────────────────────────────

/**
 * Cancel in the folder rename dialog: nothing changes and the vault stays
 * closed, as Cancel in the migration dialog leaves it.
 */
export function cancelFolderRename(): void {
  const pending = app.folderRename;
  app.folderRename = null;
  if (pending && app.activeVaultId === pending.id) {
    app.activeVaultId = null;
    app.pages = [];
    vaultPages = [];
    vaultObjectsOnly = [];
    app.temporary = [];
    app.treeObjects = null;
    app.currentUuid = null;
    app.viewer = null;
    app.diff = null;
    app.mainView = null;
    app.currentContent = '';
  }
}

/**
 * "Rename folder" in the folder rename dialog: the vault's folder becomes
 * `<slug>.cerbo` next to it, then the vault opens. Rejects with the reason
 * when the rename fails (the dialog stays open and shows it); a rename cut
 * short is offered to finish.
 */
export async function runFolderRename(): Promise<void> {
  const pending = app.folderRename;
  if (!pending) return;
  try {
    await invoke<MoveReport>('vault_folder_rename', { vaultId: pending.id });
  } catch (e) {
    await checkPendingMove();
    throw e;
  }
  app.folderRename = null;
  await loadVaults();
  await openVault(pending.id);
}

/**
 * Rename in Vault info: the vault's name, README heading and folder (spec
 * `vault-folder-name`, "Rename a vault with its folder"). The window lets go
 * of the vault for the rename and opens it again afterwards, whatever the
 * outcome; a failure is thrown for the dialog to show.
 */
export async function renameVault(vaultId: string, name: string): Promise<RenameReport> {
  await runEditorLeaveHooks();
  const open = app.activeVaultId === vaultId;
  let report: RenameReport;
  try {
    report = await invoke<RenameReport>('vault_rename', { vaultId, name });
  } catch (e) {
    await checkPendingMove();
    await loadVaults();
    if (open) await openVault(vaultId);
    throw e;
  }
  await loadVaults();
  if (open) await openVault(vaultId);
  return report;
}

/** Look for a move that was cut short (`move.toml`), to offer finishing it. */
export async function checkPendingMove(): Promise<void> {
  try {
    app.pendingMove = await invoke<PendingMove | null>('vault_move_pending');
  } catch (e) {
    console.error('Failed to check for an unfinished move:', e);
  }
}

/**
 * "Finish move": rerun the move cut short, which finishes it, then open the
 * vault again when it is the active one (the window let go of it).
 */
export async function finishPendingMove(): Promise<void> {
  const pending = app.pendingMove;
  if (!pending || app.pendingMoveBusy) return;
  app.pendingMoveBusy = true;
  app.pendingMoveError = null;
  let failure: string | null = null;
  try {
    await runEditorLeaveHooks();
    app.loading = true;
    app.loadingMessage = 'Moving vault…';
    try {
      await invoke<MoveReport>('vault_move', { vaultId: pending.id });
      app.pendingMove = null;
    } catch (e) {
      failure = String(e);
    }
    await loadVaults();
    if (app.activeVaultId === pending.id) await openVault(pending.id);
  } finally {
    app.loading = false;
    app.pendingMoveBusy = false;
  }
  if (failure) app.pendingMoveError = failure;
}

/** "New vault": create it (in storage when `path` is empty), then open it. */
export async function createVault(name: string, path: string): Promise<void> {
  const vault = await invoke<Vault>('vault_create', createVaultArgs(name, path));
  await loadVaults();
  await openVault(vault.id);
}

/** "Show folder": open the vault's folder in the file manager. */
export async function showVaultFolder(vaultId: string | null = app.activeVaultId): Promise<void> {
  if (!vaultId) return;
  try {
    await invoke('vault_show_folder', { vaultId });
  } catch (e) {
    setError(`Could not open the folder: ${String(e)}`);
  }
}

// ── Removing vaults from the list ─────────────────────────────────────────────

/** Ask the backend which registered vaults have lost their folder. */
export async function refreshMissingVaults(): Promise<void> {
  try {
    app.missingVaultIds = await invoke<string[]>('vault_missing');
  } catch (e) {
    setError(String(e));
  }
}

/**
 * Ask before removing `ids` from the list (one vault, or with `missing` every
 * vault whose folder is gone). Their files are never touched.
 */
export function askRemoveVaults(ids: string[], opts: { missing?: boolean; fromSelector?: boolean } = {}): void {
  if (ids.length === 0) return;
  closeAllDialogs();
  app.confirmRemoveVault = { ids, missing: !!opts.missing, fromSelector: !!opts.fromSelector };
}

/** Leave the window without a vault, as Cancel in the migration dialog does. */
function closeOpenVault(): void {
  app.activeVaultId = null;
  app.pages = [];
  vaultPages = [];
  vaultObjectsOnly = [];
  app.temporary = [];
  app.treeObjects = null;
  app.currentUuid = null;
  app.viewer = null;
  app.diff = null;
  app.mainView = null;
  app.currentContent = '';
}

/**
 * Remove the vaults the confirmation asked about from the registry. When the
 * open vault goes, the one the backend makes active is opened, or the window
 * is left without a vault. Files stay where they are.
 */
export async function removeVaults(): Promise<void> {
  const pending = app.confirmRemoveVault;
  if (!pending) return;
  const openId = app.activeVaultId;
  const closesOpen = !!openId && pending.ids.includes(openId);
  // Unsaved edits of the open vault are saved while it is still registered.
  if (closesOpen) await runEditorLeaveHooks();
  if (pending.missing) {
    await invoke('vault_remove_missing');
  } else {
    for (const id of pending.ids) await invoke('vault_remove', { id });
  }
  app.confirmRemoveVault = null;
  await loadVaults();
  await refreshMissingVaults();
  if (closesOpen) {
    const next = app.activeVaultId;
    closeOpenVault();
    if (next) await openVault(next);
  }
  if (pending.fromSelector) app.showVaultSelector = true;
}

/** Cancel in the remove confirmation: nothing changes. */
export function cancelRemoveVaults(): void {
  const pending = app.confirmRemoveVault;
  app.confirmRemoveVault = null;
  if (pending?.fromSelector) app.showVaultSelector = true;
}

/**
 * Cancel in the migration dialog: nothing changes on disk and the vault stays
 * closed. A vault that was open before keeps being shown; one picked at start
 * (no vault open yet) leaves the window without a vault.
 */
export function cancelMigration(): void {
  const pending = app.migration;
  app.migration = null;
  if (pending && app.activeVaultId === pending.vaultId) {
    app.activeVaultId = null;
    app.pages = [];
    vaultPages = [];
    vaultObjectsOnly = [];
    app.temporary = [];
    app.treeObjects = null;
    app.currentUuid = null;
    app.viewer = null;
    app.diff = null;
    app.mainView = null;
    app.currentContent = '';
  }
}

/**
 * Migrate in the migration dialog: move the vault to the flat layout, then
 * open it. With `git` ("Create repository and migrate", or Migrate in a vault
 * that is its own repository) the old state is committed first and the
 * migration after, creating the repository when there is none.
 */
export async function runMigration(git = false): Promise<void> {
  const pending = app.migration;
  if (!pending) return;
  // Committing needs an author; Cancel there leaves the dialog open.
  if (git && !(await ensureGitIdentity('migration'))) return;
  const done = await invoke<MigrationDone>('vault_migrate', { vaultId: pending.vaultId, git });
  app.migration = null;
  const warnings = guideWarningMessage(done.guideWarnings);
  await openVault(pending.vaultId);
  if (warnings) setError(warnings);
}

/**
 * Cancel in the fetch dialog: nothing is fetched and the vault stays closed,
 * as Cancel in the migration dialog leaves it.
 */
export function cancelFetch(): void {
  const pending = app.notFetched;
  app.notFetched = null;
  if (pending && app.activeVaultId === pending.vaultId) {
    app.activeVaultId = null;
    app.pages = [];
    vaultPages = [];
    vaultObjectsOnly = [];
    app.temporary = [];
    app.treeObjects = null;
    app.currentUuid = null;
    app.viewer = null;
    app.diff = null;
    app.mainView = null;
    app.currentContent = '';
  }
}

/**
 * Fetch in the fetch dialog: cerboid initialises only that submodule and
 * downloads its attachments; the vault then opens, under the id of its own
 * `cerbo.toml`. Rejects with the reason when the fetch fails (the dialog
 * stays open and shows it).
 */
export async function runFetch(): Promise<void> {
  const pending = app.notFetched;
  if (!pending) return;
  // A private remote opens the sign-in dialog, and the fetch runs again with
  // what the person typed (spec `vault-git-credentials`).
  const fetched = await withCredentials(
    (typed, ssh) =>
      invoke<FetchedVault>('vault_fetch', { vaultId: pending.vaultId, ...credentialArgs(typed), ...sshArgs(ssh) }),
    askCredentials('Fetch'),
    askSsh('Fetch'),
  );
  app.notFetched = null;
  await loadVaults();
  const id = fetchedVaultId(app.vaults, fetched, pending.vaultId);
  await openVault(id);
  const note = notDownloadedText(fetched.not_downloaded.length);
  if (note) setError(note);
}

export async function addVault(name: string, path: string): Promise<void> {
  try {
    await invoke('vault_add', { name, path });
    await loadVaults();
    const added = app.vaults.find((v) => v.name === name && v.path === path);
    if (added) await openVault(added.id);
  } catch (e) {
    setError(String(e));
    throw e;
  }
}


export async function quickAddVault(): Promise<void> {
  try {
    // No folder picker on a phone: "New vault" asks for a name and puts the
    // vault in Cerbo's storage, which is in the app's own storage there.
    if (IS_MOBILE) {
      closeAllDialogs();
      app.showNewVault = true;
      return;
    }
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: await homeDir(),
    });
    if (selected && typeof selected === 'string') {
      app.loading = true;
      app.loadingMessage = 'Adding vault...';
      const parts = selected.split(/[\\/]/);
      const last = parts.pop() || parts.pop(); // handle trailing slash
      const name = last || 'New Vault';
      
      await addVault(name, selected);
      closeAllDialogs();
    }
  } catch (e) {
    console.error('Failed to add vault', e);
    setError(String(e));
  } finally {
    app.loading = false;
  }
}

export async function loadPages(): Promise<void> {
  if (!app.activeVaultId) return;
  // First, so a temporary object renamed in the window shows its new title.
  await loadTemporary();
  try {
    vaultPages = await invoke<PageMeta[]>('page_list');
    mergeTemporary();
  } catch (e) {
    setError(String(e));
  }
  try {
    const objects = await invoke<TreeObject[]>('object_list');
    app.treeObjects = objects.filter((o) => o.objectType !== 'View');
  } catch (e) {
    // The tree still shows the pages.
    app.treeObjects = null;
    console.error('Failed to list objects:', e);
  }
  // A layout that cannot be read leaves the tree in default order and says so.
  try {
    app.layout = await invoke<TreeLayout>('tree_layout');
  } catch (e) {
    app.layout = EMPTY_LAYOUT;
    setError(String(e));
  }
  // Titles and missing pages in the active view follow the pages.
  if (app.activeViewId) void loadActiveView();
}

// ── Temporary objects (spec `temporary-objects`) ─────────────────────────────

// The vault's own pages and objects, without the temporary ones that
// `app.pages` and `app.vaultObjects` also hold.
let vaultPages: PageMeta[] = [];
let vaultObjectsOnly: VaultObject[] = [];

/** Whether `uuid` was a temporary object that is deleted now (`temporary_gone`). */
async function wasTemporary(uuid: string): Promise<boolean> {
  try {
    return await invoke<boolean>('temporary_gone', { uuid });
  } catch {
    return false;
  }
}

function mergeTemporary(): void {
  app.pages = pagesWithTemporary(vaultPages, app.temporary) as PageMeta[];
  app.vaultObjects = objectsWithTemporary(vaultObjectsOnly, app.temporary) as VaultObject[];
}

/** Whether `uuid` is a temporary object of the open vault. */
export function isTemporary(uuid: string | null | undefined): boolean {
  return !!uuid && app.temporary.some((t) => t.uuid === uuid);
}

/** The pages of the vault itself: what search and link autocomplete offer. */
export function vaultOnlyPages(): PageMeta[] {
  return withoutTemporary(app.pages, app.temporary);
}

/** The objects of the vault itself, without the temporary ones. */
export function vaultOnlyObjects(): VaultObject[] {
  return withoutTemporary(app.vaultObjects, app.temporary);
}

/** The object in the main area, when it is temporary. */
export function openTemporary(): TemporaryObject | null {
  const uuid = app.viewer?.uuid ?? app.currentUuid;
  return app.temporary.find((t) => t.uuid === uuid) ?? null;
}

/** Read the open vault's temporary objects again. */
export async function loadTemporary(): Promise<void> {
  const vaultId = app.activeVaultId;
  if (!vaultId) return;
  try {
    const list = await invoke<TemporaryObject[]>('temporary_list', { vaultId });
    if (app.activeVaultId !== vaultId) return;
    app.temporary = list;
    mergeTemporary();
  } catch (e) {
    // No daemon: there are no temporary objects to show either.
    console.error('Failed to list temporary objects:', e);
  }
}

/** The temporary objects of every registered vault, for the quit dialog. */
export async function listUnsavedTemporary(): Promise<UnsavedTemporary[]> {
  const found: UnsavedTemporary[] = [];
  for (const vault of app.vaults) {
    try {
      const list = await invoke<TemporaryObject[]>('temporary_list', { vaultId: vault.id });
      for (const object of list) {
        found.push({
          ...object,
          vaultId: vault.id,
          vaultName: vault.id === app.activeVaultId ? null : vault.name,
          saved: false,
          error: null,
        });
      }
    } catch {
      // A vault the daemon does not serve has no temporary objects.
    }
  }
  return found;
}

/**
 * Make temporary object `uuid` of vault `vaultId` (default: the open one) an
 * object of that vault, after the editor saved what was typed into it.
 * Rejects with the reason when it cannot be written.
 */
export async function saveTemporary(uuid: string, vaultId: string | null = app.activeVaultId): Promise<void> {
  if (!vaultId) return;
  app.savingTemporary = uuid;
  try {
    await runEditorLeaveHooks();
    await invoke('temporary_save', { vaultId, uuid });
    if (vaultId === app.activeVaultId) {
      await Promise.all([loadPages(), loadVaultObjects()]);
      if (app.currentUuid === uuid) {
        revealPage(uuid);
        void loadAttachments(uuid);
      }
    }
  } finally {
    app.savingTemporary = null;
  }
}

/** `saveTemporary` for a button: a failure shows as the app's error. */
export async function saveTemporaryHere(uuid: string): Promise<void> {
  try {
    await saveTemporary(uuid);
  } catch (e) {
    setError(`Could not save to the vault: ${errorMessage(e)}`);
  }
}

/** Delete temporary object `uuid` of the open vault at once (after the confirmation). */
export async function discardTemporary(uuid: string): Promise<void> {
  const vaultId = app.activeVaultId;
  if (!vaultId) return;
  try {
    await invoke('temporary_discard', { vaultId, uuid });
    await afterTemporaryGone(uuid);
  } catch (e) {
    setError(`Could not discard: ${errorMessage(e)}`);
  }
}

/** A temporary object is gone: leave it for what was open before it. */
async function afterTemporaryGone(uuid: string): Promise<void> {
  const wasOpen = app.viewer?.uuid === uuid || (!app.viewer && app.currentUuid === uuid);
  await loadTemporary();
  if (!wasOpen) return;
  app.diff = null;
  const before = previousStep(uuid);
  if (before) {
    await openCerboObject(before);
  } else if (vaultPages.length > 0) {
    app.viewer = null;
    await openPage(vaultPages[0].uuid);
  } else {
    app.viewer = null;
    app.currentUuid = null;
    app.currentContent = '';
  }
}

/** The newest history step before the current one that still opens and is not `uuid`. */
function previousStep(uuid: string): string | null {
  for (let i = Math.min(app.historyIndex, app.history.length - 1); i >= 0; i--) {
    const step = app.history[i];
    if (step === uuid) continue;
    const kind = targetOf(step).kind;
    if (kind === 'page' || kind === 'viewer') return step;
  }
  return null;
}

function errorMessage(e: unknown): string {
  if (e instanceof Error) return e.message;
  if (typeof e === 'object' && e !== null && 'message' in e) return String((e as { message: unknown }).message);
  return String(e);
}

/**
 * Follow the daemon's `temporary_changed` events: a temporary object an agent
 * made opens in the main area at once (after the open object's edits are
 * saved), a changed one is read again, a saved or removed one leaves the list.
 * The events are handled one after another, in the order they came: an agent
 * that makes two objects in a row ends on the second, also when the first is
 * slower to open.
 * Returns the unlisten function.
 */
export function initTemporary(eventName: string): Promise<UnlistenFn> {
  let queue: Promise<void> = Promise.resolve();
  return listen<unknown>(eventName, (message) => {
    const event = message.payload;
    if (!isTemporaryChangedEvent(event) || event.vault !== app.activeVaultId) return;
    queue = queue.then(async () => {
      switch (event.change) {
        case 'created':
          await loadTemporary();
          if (isTemporary(event.object)) {
            await runEditorLeaveHooks();
            await openCerboObject(event.object);
          }
          break;
        case 'changed':
          await loadTemporary();
          await refreshOpenPage(event.object);
          break;
        case 'saved':
          await Promise.all([loadPages(), loadVaultObjects()]);
          break;
        case 'removed':
          await afterTemporaryGone(event.object);
          break;
      }
    }).catch((e) => console.error('Failed to follow a temporary object:', e));
  });
}

/** Show page `uuid`'s text as it is on disk now, when it is open and has no unsaved edits. */
async function refreshOpenPage(uuid: string): Promise<void> {
  if (app.viewer || app.currentUuid !== uuid || app.pageUnsaved) return;
  try {
    const content = await invoke<string>('page_read', { uuid });
    if (app.currentUuid === uuid && !app.pageUnsaved && content !== app.currentContent) app.currentContent = content;
  } catch (e) {
    console.error('Failed to read the temporary page again:', e);
  }
}

export async function loadPrefixMap(): Promise<void> {
  app.prefixMap = null;
  if (!app.activeVaultId) return;
  try {
    app.prefixMap = await invoke<PrefixMap>('prefix_map_get');
  } catch (e) {
    // Mentions still render, only without types; opening the vault goes on.
    console.error('Failed to load prefix map:', e);
  }
}

/**
 * Run a read-only SPARQL query on the open vault (the console). The query is
 * remembered even when it fails, so a typo is not lost on reopen. Rejects with
 * the command's `{ kind, message? }` error.
 */
export async function runSparqlQuery(query: string): Promise<SparqlResponse> {
  app.lastSparqlQuery = query;
  void saveUiSettings();
  return invoke<SparqlResponse>('sparql_query', { query });
}

export async function loadVaultObjects(): Promise<void> {
  if (!app.activeVaultId) return;
  try {
    vaultObjectsOnly = await invoke<VaultObject[]>('vault_objects_list', { vaultId: app.activeVaultId });
    mergeTemporary();
  } catch (e) {
    setError(String(e));
  }
}

/** Emitted by the vault's file watcher; see `VAULT_OBJECTS_CHANGED_EVENT` in `src-tauri/src/index.rs`. */
export const VAULT_OBJECTS_CHANGED_EVENT = 'vault-objects-changed';

/**
 * Reload the open vault's lists when its objects changed on disk, also from
 * outside the app (spec `vault-outside-changes`): an import, the CLI or an
 * outside agent adds, removes or renames an object, and links, the tree,
 * search and views follow without the vault being reopened.
 */
export function initVaultObjectEvents(): Promise<UnlistenFn> {
  return listen<{ vaultId: string }>(VAULT_OBJECTS_CHANGED_EVENT, (event) => {
    if (!app.activeVaultId || event.payload.vaultId !== app.activeVaultId) return;
    void Promise.all([loadPages(), loadVaultObjects(), loadViews(), loadPrefixMap()]);
  });
}

export interface OpenPageOptions {
  pushToHistory?: boolean;
  /** Leave the vault history or the trash open over the page. */
  keepMainView?: boolean;
}

/** Record `uuid` as the current back/forward step (spec `navigation-history`). */
function pushHistory(uuid: string): void {
  const next = pushStep({ steps: app.history, index: app.historyIndex }, uuid);
  app.history = next.steps;
  app.historyIndex = next.index;
}

export async function openPage(uuid: string, options?: OpenPageOptions): Promise<void> {
  if (!app.activeVaultId) return;
  const pushToHistory = options?.pushToHistory ?? true;

  if (pushToHistory) pushHistory(uuid);

  // Opening any object closes the diff (change `agent-change-diff`).
  app.diff = null;
  if (!options?.keepMainView) app.mainView = null;
  try {
    const content = await invoke<string>('page_read', { uuid });
    app.viewer = null;
    app.currentUuid = uuid;
    app.currentContent = content;
    // A temporary object is not in the tree, is not what the vault reopens
    // with, and has no attachments of its own.
    if (isTemporary(uuid)) {
      app.attachments = [];
      return;
    }
    revealPage(uuid);
    await invoke('vault_update_last_page', { vaultId: app.activeVaultId, uuid });
    const v = activeVault();
    if (v) v.lastOpenPage = uuid;

    // Backlinks, outgoing links and similar notes belong to the Links tab,
    // which loads them itself while it is visible (spec `desktop-right-panel`,
    // design D3); loading them here too would load twice, and while hidden.
    await loadAttachments(uuid);
  } catch (e) {
    setError(String(e));
  }
}

/**
 * Show a change to object `uuid` (what the agent did in one turn, what a
 * commit did), named `title`: the object opens as its kind opens (so its
 * title, tree row and right panel follow) with a word diff of each file in
 * `files` in place of its editor or viewer (spec `object-types`). A floating
 * panel over the editor closes so the diff is seen.
 */
export async function openDiff(uuid: string, files: DiffFile[], title: string): Promise<void> {
  if (!canOpenObject(uuid)) return;
  await openCerboObject(uuid);
  app.mainView = null;
  app.diff = { uuid, title, files };
  if (app.overlay) closeOverlay();
}

/** Leave the diff: the object shows in its editor or viewer again, as it is now. */
export function closeDiff(): void {
  app.diff = null;
}

/**
 * Show or hide a vault-wide view (the vault history, the trash) in the main
 * area, in place of the editor or viewer. Asking for the one that shows
 * closes it. Dialogs and a floating panel over the editor close so it is
 * seen.
 */
export function toggleMainView(view: 'history' | 'trash'): void {
  const next = app.mainView === view && !app.diff ? null : view;
  closeAllDialogs();
  app.diff = null;
  app.mainView = next;
  if (next !== 'history') app.historyCommit = null;
  if (next && app.overlay) closeOverlay();
}

/**
 * After object `uuid` changed on disk under the window (a discard, a restore
 * from the trash): the lists again, and the open object when it is that one,
 * with its content as it is now, or the page behind it when it left the
 * vault. The vault-wide view in the main area is not touched: the person may
 * open or close one while the lists are read.
 */
export async function refreshAfterObjectChange(uuid: string): Promise<void> {
  await Promise.all([loadPages(), loadVaultObjects()]);
  const exists = canOpenObject(uuid);
  if (app.viewer?.uuid === uuid && !exists) app.viewer = null;
  if (app.currentUuid === uuid) {
    if (exists) {
      try {
        app.currentContent = await invoke<string>('page_read', { uuid });
      } catch (e) {
        setError(String(e));
      }
    } else if (app.pages.length > 0) {
      await openPage(app.pages[0].uuid, { pushToHistory: false, keepMainView: true });
    } else {
      app.currentUuid = null;
      app.currentContent = '';
      app.backlinks = [];
      app.outgoingLinks = [];
    }
  }
}

export function closeMainView(): void {
  app.diff = null;
  app.mainView = null;
  app.historyCommit = null;
}

/**
 * Show a change, named `title`, as a word diff over the vault history: of an
 * object that may be trashed or gone, so nothing is opened. "Close diff"
 * comes back to the history.
 */
export function openHistoryDiff(uuid: string, files: DiffFile[], title: string): void {
  app.mainView = 'history';
  app.diff = { uuid, title, files };
  if (app.overlay) closeOverlay();
}

/**
 * Open object `uuid` of the open vault the way its kind is opened: a page in
 * the editor, an object a viewer plugin shows (a database) in its viewer, an
 * attachment in the system's default application, a view in the sidebar. Used by `cerbo:` links in pages and in the agent's replies.
 */
/** Whether `openCerboObject(uuid)` opens something (search lists only those). */
export function canOpenObject(uuid: string): boolean {
  return targetOf(uuid).kind !== 'missing';
}

/** Where object `uuid` of the open vault opens. */
function targetOf(uuid: string) {
  return openTarget(uuid, {
    pages: app.pages,
    objects: app.vaultObjects,
    views: app.views,
    viewerFor: (object) => viewerFor(object)?.id ?? null,
  });
}

export async function openCerboObject(uuid: string): Promise<void> {
  const target = targetOf(uuid);
  switch (target.kind) {
    case 'page':
      await openPage(target.uuid);
      break;
    case 'viewer':
      pushHistory(target.uuid);
      app.diff = null;
      app.mainView = null;
      app.viewer = { uuid: target.uuid, viewer: target.viewer };
      break;
    case 'attachment':
      try {
        await invoke('attachment_open', { uuid: target.uuid, filename: attachmentFileName(target.title) });
      } catch (e) {
        setError(String(e));
      }
      break;
    case 'view':
      app.diff = null;
      app.mainView = null;
      await setActiveView(target.uuid);
      break;
    case 'missing':
      // A link from the chat to a temporary object that was deleted, in this
      // run or when Cerbo closed.
      setError((await wasTemporary(target.uuid)) ? TEMPORARY_TEXT.gone : `Nothing in this vault has the id ${target.uuid}.`);
      break;
  }
}

/**
 * Open object `uuid` of vault `vaultId` (null: the open vault), switching to
 * that vault first when it is another registered one.
 */
export async function openCerboObjectIn(vaultId: string | null, uuid: string): Promise<void> {
  if (vaultId && vaultId !== app.activeVaultId) {
    if (!app.vaults.some((v) => v.id === vaultId)) {
      setError(`The link points to a vault that is not registered here (${vaultId}).`);
      return;
    }
    await openVault(vaultId);
    if (app.activeVaultId !== vaultId) return;
  }
  await openCerboObject(uuid);
}

/**
 * Open the `cerbo:` link another application handed to Cerbo, if one waits
 * (spec `os-link-handler`): from the command line at start, or from a later
 * launch while Cerbo runs.
 */
export async function openPendingSystemLink(): Promise<void> {
  let href: string | null;
  try {
    href = await invoke<string | null>('link_take');
  } catch {
    return; // A build without the command (Android).
  }
  if (!href) return;
  const link = systemLink(href);
  if (link.kind === 'invalid') {
    setError(link.message);
    return;
  }
  await openCerboObjectIn(link.vault, link.uuid);
}

/** Open links handed over while Cerbo runs; returns the unlisten function. */
export function initSystemLinks(): Promise<UnlistenFn> {
  return listen('link-open', () => void openPendingSystemLink());
}

// Next/previous follow the sidebar: the visible rows in tree order that open
// in Cerbo, pages and objects with a viewer (change
// `step-through-all-tree-objects`), from the object that is shown.
function stepOrder(): string[] {
  return steppableUuids(visibleRows(), (uuid) => {
    const kind = targetOf(uuid).kind;
    return kind === 'page' || kind === 'viewer';
  });
}

function shownUuid(): string {
  return app.viewer?.uuid ?? app.currentUuid ?? '';
}

export async function openNextPage(): Promise<void> {
  const order = stepOrder();
  if (order.length === 0) return;
  const currentIndex = order.indexOf(shownUuid());
  await openCerboObject(order[(currentIndex + 1) % order.length]);
}

export async function openPrevPage(): Promise<void> {
  const order = stepOrder();
  if (order.length === 0) return;
  const currentIndex = order.indexOf(shownUuid());
  const prevIndex = currentIndex < 0 ? order.length - 1 : (currentIndex - 1 + order.length) % order.length;
  await openCerboObject(order[prevIndex]);
}

// ── Sidebar tree (spec `desktop-page-tree`, design D5, D6) ───────────────────

/** What the "All notes" tree lists: every object but views, or the pages until objects are loaded. */
export function treeEntries(): TreePage[] {
  return app.treeObjects ?? app.pages;
}

/** The object types present in the open vault, for the type filter, in a fixed order. */
export function treeTypes(): string[] {
  const present = new Set(treeEntries().map((e) => currentType(entryType(e))));
  // In the order of core's type table (spec `object-types`).
  const order = objectTypes().map((t) => t.type);
  const known = order.filter((t) => present.has(t));
  return [...known, ...[...present].filter((t) => !order.includes(t)).sort()];
}

/** Read which object types the tree hides in vault `vaultId` (attachments and memories by default). */
export async function loadHiddenTypes(vaultId: string): Promise<void> {
  try {
    // A filter saved before notes were called `Note` names them `Product`.
    app.hiddenTypes = [...new Set((await invoke<string[]>('ui_tree_filter_get', { vaultId })).map(currentType))];
  } catch (e) {
    app.hiddenTypes = ['Attachment', 'Memory'];
    console.error('Failed to read the tree filter:', e);
  }
}

/** Show or hide object type `type` in the tree and remember it for this vault on this device. */
export async function setTypeShown(type: string, shown: boolean): Promise<void> {
  const vaultId = app.activeVaultId;
  if (!vaultId) return;
  const next = shown ? app.hiddenTypes.filter((t) => t !== type) : [...new Set([...app.hiddenTypes, type])];
  app.hiddenTypes = next;
  try {
    await invoke('ui_tree_filter_set', { vaultId, types: next });
  } catch (e) {
    setError(String(e));
  }
}

/** Whether the sidebar shows a view rather than the default tree. */
export function inView(): boolean {
  return app.activeViewId !== null && app.viewData !== null;
}

/** The sidebar tree: the active view's, or `app.pages` in the vault layout's order. */
export function pageTree(): TreeNode[] {
  if (inView() && app.viewData) return buildViewTree(app.viewData.nodes);
  return buildPageTree(treeEntries(), app.layout, new Set(app.hiddenTypes));
}

/** The collapsed folders of what the sidebar shows. */
export function collapsedPaths(): ReadonlySet<string> {
  return new Set(inView() ? app.viewCollapsed : app.collapsedFolders);
}

/** The sidebar rows: the tree minus collapsed subtrees. */
export function visibleRows(): TreeRow[] {
  return flattenVisible(pageTree(), collapsedPaths());
}

// ── Views (spec `desktop-view-switcher`) ─────────────────────────────────────

/** Reload the vault's view list (also when the dropdown opens: an agent may have added one). */
export async function loadViews(): Promise<void> {
  try {
    app.views = await invoke<ViewMeta[]>('view_list');
  } catch (e) {
    app.views = [];
    console.error('Failed to list views:', e);
  }
}

/** Load the active view's tree; an id that fails to load leaves the default tree and says why. */
export async function loadActiveView(): Promise<void> {
  const id = app.activeViewId;
  if (!id) {
    app.viewData = null;
    app.viewNodes = [];
    app.viewError = null;
    return;
  }
  try {
    const [data, nodes] = await Promise.all([
      invoke<ViewData>('view_get', { uuid: id }),
      invoke<StoredNode[]>('view_nodes', { uuid: id }),
    ]);
    if (app.activeViewId !== id) return;
    app.viewData = data;
    app.viewNodes = nodes;
    app.viewError = null;
  } catch (e) {
    if (app.activeViewId !== id) return;
    app.viewData = null;
    app.viewNodes = [];
    app.viewError = String(e);
  }
}

/** Restore the vault's remembered view; one that no longer exists is dropped. */
async function restoreActiveView(vaultId: string): Promise<void> {
  app.viewCollapsed = [];
  await loadViews();
  const saved = app.uiActiveViews[vaultId];
  // The default view's own uuid means the folder tree, as no choice does.
  const shown = viewIdToShow(saved, app.views);
  app.activeViewId = shown && app.views.some((v) => v.uuid === shown) ? shown : null;
  if (saved && !app.activeViewId) {
    delete app.uiActiveViews[vaultId];
    invoke('ui_settings_set_active_view', { vaultId, viewId: null }).catch(() => {});
  }
  await loadActiveView();
}

/**
 * Show view `id` (null or the default view's uuid: "All notes") and remember
 * the choice for this vault. "All notes" is remembered as no choice.
 */
export async function setActiveView(requested: string | null): Promise<void> {
  const id = viewIdToShow(requested, app.views);
  const vaultId = app.activeVaultId;
  if (!vaultId || app.activeViewId === id) return;
  app.activeViewId = id;
  app.viewCollapsed = [];
  if (id) app.uiActiveViews[vaultId] = id;
  else delete app.uiActiveViews[vaultId];
  invoke('ui_settings_set_active_view', { vaultId, viewId: id }).catch((e) => {
    console.error('Failed to save the sidebar view:', e);
  });
  await loadActiveView();
}

async function saveViewNodes(id: string, nodes: StoredNode[]): Promise<void> {
  try {
    await invoke('view_update', { uuid: id, title: null, nodes });
  } catch (e) {
    setError(String(e));
    return;
  }
  if (app.activeViewId === id) await loadActiveView();
}

/** Replace the active view's stored tree with `nodes` (a drag/drop result). */
export async function saveActiveViewNodes(nodes: StoredNode[]): Promise<void> {
  const id = app.activeViewId;
  if (!id || !inView()) return;
  await saveViewNodes(id, nodes);
}

/** Take the node at `path` out of the active view; the page itself stays. */
export async function viewRemoveNode(path: number[]): Promise<void> {
  const id = app.activeViewId;
  if (!id || !inView()) return;
  await saveViewNodes(id, removeAt(app.viewNodes, path));
}

/** Move the node at `path` one place among its siblings in the active view. */
export async function viewMoveNode(path: number[], delta: -1 | 1): Promise<void> {
  const id = app.activeViewId;
  if (!id || !inView()) return;
  const next = moveAt(app.viewNodes, path, delta);
  if (next !== app.viewNodes) await saveViewNodes(id, next);
}

/** Add a reference to object `uuid` at the end of view `viewId`, whether or not it is the active one. */
export async function addObjectToView(viewId: string, uuid: string): Promise<void> {
  try {
    const stored = viewId === app.activeViewId && inView()
      ? app.viewNodes
      : await invoke<StoredNode[]>('view_nodes', { uuid: viewId });
    await invoke('view_update', { uuid: viewId, title: null, nodes: appendObject(stored, uuid) });
  } catch (e) {
    setError(String(e));
    return;
  }
  if (app.activeViewId === viewId) await loadActiveView();
}

/** The older name of {@link addObjectToView}. */
export const addPageToView = addObjectToView;

/** Set the collapsed folders of the open vault and remember them in ui.toml. */
export function setCollapsedFolders(paths: string[]): void {
  const vaultId = app.activeVaultId;
  if (!vaultId) return;
  const next = pruneCollapsed(paths, treeEntries(), app.layout);
  const unchanged = next.length === app.collapsedFolders.length && next.every((p) => app.collapsedFolders.includes(p));
  app.collapsedFolders = next;
  if (unchanged) return;
  app.uiCollapsedFolders[vaultId] = next;
  invoke('ui_settings_set_collapsed_folders', { vaultId, paths: next }).catch((e) => {
    console.error('Failed to save collapsed folders:', e);
  });
}

export function collapseFolder(path: string): void {
  if (inView()) {
    if (!app.viewCollapsed.includes(path)) app.viewCollapsed = [...app.viewCollapsed, path];
    return;
  }
  if (!app.collapsedFolders.includes(path)) setCollapsedFolders([...app.collapsedFolders, path]);
}

export function expandFolder(path: string): void {
  if (inView()) {
    app.viewCollapsed = app.viewCollapsed.filter((p) => p !== path);
    return;
  }
  if (app.collapsedFolders.includes(path)) setCollapsedFolders(app.collapsedFolders.filter((p) => p !== path));
}

export function toggleFolder(path: string): void {
  if (collapsedPaths().has(path)) expandFolder(path);
  else collapseFolder(path);
}

/** Expand every folder on the page's path so its row is visible. */
export function revealPage(uuid: string): void {
  const page = app.pages.find((p) => p.uuid === uuid);
  if (!page) return;
  const next = revealPath(app.collapsedFolders, page.virtualPath);
  if (next.length !== app.collapsedFolders.length) setCollapsedFolders(next);
}

/**
 * Show the page tree and select the folder `path`, expanding its parents
 * (spec `desktop-window-toolbar`, "Folder segment reveals the folder").
 */
export function revealFolder(path: string): void {
  showPanelNow('tree');
  const parent = ancestorFolders(path).slice(0, -1).at(-1) ?? null;
  const next = revealPath(app.collapsedFolders, parent);
  if (next.length !== app.collapsedFolders.length) setCollapsedFolders(next);
  // Reassign through null so picking the same folder again refocuses it.
  app.revealedFolder = null;
  app.revealedFolder = path;
}

export interface FolderRenameReport {
  changed: string[];
  failed: [string, string][];
}

/** Move a page to `path` (null for the root) and show it in its new folder. */
export async function movePage(uuid: string, path: string | null): Promise<void> {
  if (!app.activeVaultId) throw new Error('No active vault');
  // The reload is queued with the write, so two quick moves cannot leave
  // `app.pages` showing the older listing.
  await vaultWrite(async () => {
    await invoke('page_move', { uuid, virtualPath: path });
    await loadPages();
  });
  setCollapsedFolders(revealPath(app.collapsedFolders, path));
}

/**
 * Rename the folder `from` to `to` on every page under it. Collapsed state
 * follows the folder. Pages that could not be moved are reported in the error
 * banner; the rest are moved.
 */
export async function renameFolder(from: string, to: string): Promise<FolderRenameReport> {
  if (!app.activeVaultId) throw new Error('No active vault');
  const report = await vaultWrite(async () => {
    const r = await invoke<FolderRenameReport>('folder_rename', { oldPrefix: from, newPrefix: to });
    await loadPages();
    return r;
  });
  setCollapsedFolders(carryCollapsed(app.collapsedFolders, from, to));
  if (report.failed.length > 0) {
    const details = report.failed.map(([uuid, err]) => `${uuid}: ${err}`).join('; ');
    setError(`${report.failed.length} pages could not be moved: ${details}`);
  }
  return report;
}

/**
 * Apply a placement (add-sidebar-ordering D6): move the page or folder when it
 * changes folder, then store the parent's new order. One reload at the end.
 */
export async function placeRow(p: Placement): Promise<void> {
  if (!app.activeVaultId) throw new Error('No active vault');
  let failed: [string, string][] = [];
  try {
    await vaultWrite(async () => {
      try {
        if (p.move?.kind === 'page') {
          await invoke('page_move', { uuid: p.move.uuid, virtualPath: p.move.to });
        } else if (p.move?.kind === 'folder') {
          const r = await invoke<FolderRenameReport>('folder_rename', { oldPrefix: p.move.from, newPrefix: p.move.to });
          failed = r.failed;
        }
        await invoke('folder_set_order', { parent: p.parent, entries: p.order });
      } finally {
        await loadPages();
      }
    });
  } finally {
    if (p.move?.kind === 'folder') setCollapsedFolders(carryCollapsed(app.collapsedFolders, p.move.from, p.move.to));
  }
  // The row lands in `parent`, which must be open to show it.
  setCollapsedFolders(revealPath(app.collapsedFolders, p.parent || null));
  if (failed.length > 0) {
    const details = failed.map(([uuid, err]) => `${uuid}: ${err}`).join('; ');
    setError(`${failed.length} pages could not be moved: ${details}`);
  }
}

/** Create an empty (pinned) folder and show it. */
export async function createFolder(path: string): Promise<void> {
  if (!app.activeVaultId) throw new Error('No active vault');
  await vaultWrite(async () => {
    await invoke('folder_create', { path });
    await loadPages();
  });
  setCollapsedFolders(revealPath(app.collapsedFolders, ancestorFolders(path).slice(0, -1).at(-1) ?? null));
}

/** Delete a folder that has no pages under it. */
export async function deleteFolder(path: string): Promise<void> {
  if (!app.activeVaultId) throw new Error('No active vault');
  await vaultWrite(async () => {
    await invoke('folder_delete', { path });
    await loadPages();
  });
}

export function triggerNewFolder(parent = '') {
  closeAllDialogs();
  app.newFolderPath = parent ? `${parent}/` : '';
  app.showNewFolder = true;
}

export function triggerImportVault() {
  closeAllDialogs();
  app.showImportVault = true;
}

export function triggerMove(uuid?: string) {
  const targetUuid = uuid || app.currentUuid;
  if (!targetUuid || !treeEntries().some((p) => p.uuid === targetUuid)) return;
  closeAllDialogs();
  app.moveUuid = targetUuid;
}

export function triggerRenameFolder(path: string) {
  closeAllDialogs();
  app.renameFolderPath = path;
}

/** The title a page made by `newPage` starts with. */
export const NEW_PAGE_TITLE = 'Untitled';

/**
 * Make a page at once, with no dialog: titled "Untitled", in folder `path` of
 * the tree, opened in Write mode with its title selected. In a view the page
 * is also added to that view, so it shows where it was made.
 */
export async function newPage(path = ''): Promise<string | undefined> {
  closeAllDialogs();
  const viewId = inView() ? app.activeViewId : null;
  try {
    const uuid = await vaultWrite(() =>
      invoke<string>('page_create', { title: NEW_PAGE_TITLE, slug: null, virtualPath: path || null }),
    );
    if (viewId) await addObjectToView(viewId, uuid);
    await loadPages();
    app.selectTitleUuid = uuid;
    app.editorTab = 'write';
    await openPage(uuid);
    return uuid;
  } catch (e) {
    setError(String(e));
    return undefined;
  }
}

/** The title a database made by `newDatabase` starts with. */
export const NEW_DATABASE_TITLE = 'Untitled database';

/**
 * Make a database at once in folder `path` (spec `object-creation`, "New
 * database"): "Untitled database" with table `Table`, opened in its viewer
 * with its title ready to edit.
 */
export async function newDatabase(path = ''): Promise<string | undefined> {
  closeAllDialogs();
  if (!app.activeVaultId) return undefined;
  try {
    const uuid = await vaultWrite(() =>
      invoke<string>('object_create', { objectType: 'Database', title: NEW_DATABASE_TITLE, virtualPath: path || null }),
    );
    await loadPages();
    await loadVaultObjects();
    app.editTitleUuid = uuid;
    await openCerboObject(uuid);
    return uuid;
  } catch (e) {
    setError(String(e));
    return undefined;
  }
}

/** The title a canvas made by `newCanvas` starts with. */
export const NEW_CANVAS_TITLE = 'Untitled canvas';

/**
 * Make an empty canvas at once in folder `path` (spec `object-creation`, "New
 * canvas"): "Untitled canvas" with no cards, opened in its viewer with its
 * title ready to edit.
 */
export async function newCanvas(path = ''): Promise<string | undefined> {
  closeAllDialogs();
  if (!app.activeVaultId) return undefined;
  try {
    const uuid = await vaultWrite(() =>
      invoke<string>('object_create', { objectType: 'Canvas', title: NEW_CANVAS_TITLE, virtualPath: path || null }),
    );
    await loadPages();
    await loadVaultObjects();
    app.editTitleUuid = uuid;
    await openCerboObject(uuid);
    return uuid;
  } catch (e) {
    setError(String(e));
    return undefined;
  }
}

/** The title a view made by `newView` starts with. */
export const NEW_VIEW_TITLE = 'Untitled view';

/**
 * Make an empty view at once, titled "Untitled view", show it in the sidebar
 * and ask for its name (spec `object-creation`, "New view").
 */
export async function newView(): Promise<string | undefined> {
  closeAllDialogs();
  if (!app.activeVaultId) return undefined;
  try {
    const uuid = await vaultWrite(() =>
      invoke<string>('object_create', { objectType: 'View', title: NEW_VIEW_TITLE, virtualPath: null }),
    );
    await loadViews();
    await setActiveView(uuid);
    app.renameViewUuid = uuid;
    return uuid;
  } catch (e) {
    setError(String(e));
    return undefined;
  }
}

/** The active view, when it is one of the person's own and not "All notes". */
export function customActiveView(): ViewMeta | null {
  const id = app.activeViewId;
  if (!id) return null;
  const view = app.views.find((v) => v.uuid === id);
  return view && !view.default ? view : null;
}

/** Ask for a new name of the active view; "All notes" has none to change. */
export function triggerRenameView(): void {
  const view = customActiveView();
  if (!view) return;
  closeAllDialogs();
  app.renameViewUuid = view.uuid;
}

/** Ask whether to delete the active view; "All notes" cannot be deleted. */
export function triggerDeleteView(): void {
  const view = customActiveView();
  if (!view) return;
  closeAllDialogs();
  app.confirmDeleteViewUuid = view.uuid;
}

/** Give view `uuid` the title `title`; throws so the dialog can show why it failed. */
export async function renameView(uuid: string, title: string): Promise<void> {
  await vaultWrite(() => invoke('object_rename', { uuid, title }));
  await loadViews();
}

/** Move view `uuid` to the trash and show "All notes" when it was shown. */
export async function deleteView(uuid: string): Promise<void> {
  await vaultWrite(() => invoke('view_delete', { uuid }));
  if (app.activeViewId === uuid) await setActiveView(null);
  await loadViews();
}

// Page changes run off the main thread in the desktop layer; queue them so they
// reach the vault in the order they were made.
export const vaultWrite = serialQueue();

export async function savePage(uuid: string, content: string): Promise<string | undefined> {
  if (!app.activeVaultId) return;
  try {
    const finalContent = await vaultWrite(() => invoke<string>('page_write', { uuid, content }));
    return finalContent;
  } catch (e) {
    setError(String(e));
  }
}

export async function createPage(title: string): Promise<string> {
  if (!app.activeVaultId) throw new Error('No active vault');
  const uuid = await vaultWrite(() => invoke<string>('page_create', { title, slug: null, virtualPath: null }));
  await loadPages();
  app.editorTab = 'write';
  await openPage(uuid);
  return uuid;
}

export async function deletePage(uuid: string): Promise<void> {
  if (!app.activeVaultId) return;
  try {
    await vaultWrite(() => invoke('page_delete', { uuid }));
    await loadPages();
    // Any tree object goes this way (spec `object-tree`): one shown in a
    // viewer gives way to the page behind it.
    if (app.viewer?.uuid === uuid) {
      app.viewer = null;
      void loadVaultObjects();
    }
    if (app.currentUuid === uuid) {
      if (vaultPages.length > 0) {
        await openPage(vaultPages[0].uuid);
      } else {
        app.currentUuid = null;
        app.viewer = null;
        app.diff = null;
        app.mainView = null;
        app.currentContent = '';
        app.backlinks = [];
        app.outgoingLinks = [];
      }
    }
  } catch (e) {
    setError(String(e));
    throw e;
  }
}

// `reopen: false` is for a page the editor already left: its title is updated
// without navigating back to it.
export async function updatePageTitle(uuid: string, newTitle: string, options?: { reopen?: boolean }): Promise<void> {
  if (!app.activeVaultId) throw new Error('No active vault');
  await vaultWrite(() => invoke('page_update_title', { uuid, newTitle }));
  await loadPages();
  if (options?.reopen ?? true) await openPage(uuid);
}

export function triggerRename(uuid?: string) {
  const targetUuid = uuid || app.currentUuid;
  if (!targetUuid) return;
  const page = app.pages.find(p => p.uuid === targetUuid);
  if (!page) {
    // An object without a page: only its title changes.
    if (!treeEntries().some((o) => o.uuid === targetUuid)) return;
    closeAllDialogs();
    app.renameObjectUuid = targetUuid;
    return;
  }

  closeAllDialogs();
  app.renameUuid = targetUuid;
  app.renameTitle = page.title;
}

/** Give tree object `uuid` the title `title`; throws so the dialog can show why it failed. */
export async function renameObject(uuid: string, title: string): Promise<void> {
  await vaultWrite(async () => {
    await invoke('object_rename', { uuid, title });
    await loadPages();
  });
  await loadVaultObjects();
}

export function triggerDelete(uuid?: string) {
  const targetUuid = uuid || app.currentUuid;
  if (!targetUuid) return;
  closeAllDialogs();
  // A temporary object has no trash: deleting it is discarding it.
  if (isTemporary(targetUuid)) {
    app.confirmDiscardTemporary = targetUuid;
    return;
  }
  app.confirmDeleteUuid = targetUuid;
}

export function extractTitle(content: string): string | null {
  const lines = content.split('\n');
  for (const line of lines) {
    if (line.trim().startsWith('# ')) {
      return line.trim().slice(2).trim();
    }
  }
  return null;
}

// Only the latest request may update the panel; an older one can finish later.
let backlinksRequest = 0;

export async function loadBacklinks(uuid: string): Promise<void> {
  if (!app.activeVaultId) return;
  const request = ++backlinksRequest;
  app.backlinksStatus = 'loading';
  app.backlinksMessage = '';
  try {
    const entries = await invoke<BacklinkEntry[]>('backlinks_get', {
      vaultId: app.activeVaultId,
      uuid,
    });
    if (request !== backlinksRequest) return;
    app.backlinks = entries;
    app.backlinksStatus = 'ready';
  } catch (e) {
    if (request !== backlinksRequest) return;
    // The page stays open and editable; only the panel shows the failure.
    const failure = backlinksFailure(e);
    app.backlinks = [];
    app.backlinksStatus = failure.status;
    app.backlinksMessage = failure.message;
  }
}

/**
 * Load the Links tab's lists (backlinks and outgoing links) of page `uuid`,
 * but only while the tab is visible: a hidden tab loads nothing (design D3).
 */
export function loadLinksWhenVisible(uuid: string | null | undefined, visible: boolean): void {
  if (!uuid || !visible) return;
  void loadBacklinks(uuid);
  void loadOutgoingLinks(uuid);
}

/** `loadSimilarNotes`, but only while the Links tab is visible. */
export function loadSimilarNotesWhenVisible(uuid: string | null | undefined, visible: boolean): void {
  if (!uuid || !visible) return;
  void loadSimilarNotes(uuid);
}

let outgoingRequest = 0;

/** Load the pages that page `uuid` links to; answers for a page left behind are dropped. */
export async function loadOutgoingLinks(uuid: string): Promise<void> {
  if (!app.activeVaultId) return;
  const request = ++outgoingRequest;
  app.outgoingStatus = 'loading';
  app.outgoingMessage = '';
  try {
    const entries = await invoke<BacklinkEntry[]>('outgoing_links_get', {
      vaultId: app.activeVaultId,
      uuid,
    });
    if (request !== outgoingRequest) return;
    app.outgoingLinks = entries;
    app.outgoingStatus = 'ready';
  } catch (e) {
    if (request !== outgoingRequest) return;
    const failure = backlinksFailure(e, 'Outgoing links');
    app.outgoingLinks = [];
    app.outgoingStatus = failure.status;
    app.outgoingMessage = failure.message;
  }
}

/**
 * Load the similar notes of page `uuid`. An answer is kept only while `uuid`
 * is still the open page (design D2); while embeddings are being enabled the
 * list loads once that ends.
 */
export async function loadSimilarNotes(uuid: string): Promise<void> {
  if (!app.activeVaultId) return;
  app.similar = similarRequested(app.similar, uuid);
  if (app.similar.status === 'enabling') return;
  await fetchSimilarNotes(uuid);
}

async function fetchSimilarNotes(uuid: string): Promise<void> {
  try {
    const response = await invoke<SimilarNotesResponse>('similar_get', { uuid });
    app.similar = similarLoaded(app.similar, app.currentUuid, response);
  } catch (e) {
    // A newer request replaced this one before it ran; that one answers.
    if (isSuperseded(e)) return;
    // The page stays open and editable; only the section shows the failure.
    app.similar = similarFailed(app.similar, app.currentUuid, uuid, e);
  }
}

/**
 * Compute the vault's embeddings ("Enable" / "Retry"), the same work as
 * `cerbo index --embeddings`, then load the open page's similar notes.
 */
export async function enableEmbeddings(): Promise<void> {
  if (!app.activeVaultId || app.similar.status === 'enabling') return;
  app.similar = enableStarted(app.similar);
  try {
    await invoke('embeddings_refresh');
  } catch (e) {
    app.similar = enableFailed(app.similar, e);
    return;
  }
  app.similar = enableSucceeded(app.similar, app.currentUuid);
  if (app.similar.uuid) await fetchSimilarNotes(app.similar.uuid);
}

/** Show a `semantic://progress` step in the similar notes section. */
export function applySemanticProgress(progress: SemanticProgress): void {
  app.similar = progressReceived(app.similar, progress);
}

/**
 * Go one step back (-1) or forward (+1) in the history (spec
 * `navigation-history`): the nearest step whose object still opens in the
 * main area, reopened as its kind opens, without adding a step.
 */
async function goToStep(dir: -1 | 1): Promise<void> {
  const index = nextStep({ steps: app.history, index: app.historyIndex }, dir, (uuid) => {
    const kind = targetOf(uuid).kind;
    return kind === 'page' || kind === 'viewer';
  });
  if (index === null) return;
  app.historyIndex = index;
  const target = targetOf(app.history[index]);
  if (target.kind === 'page') {
    await openPage(target.uuid, { pushToHistory: false });
  } else if (target.kind === 'viewer') {
    app.diff = null;
    app.mainView = null;
    app.viewer = { uuid: target.uuid, viewer: target.viewer };
  }
}

export async function goBack(): Promise<void> {
  await goToStep(-1);
}

export async function goForward(): Promise<void> {
  await goToStep(1);
}

/** One attachment a page links to, as `attachment_list` returns it. */
export interface AttachmentInfo {
  /** The attachment object's own UUID. */
  uuid: string;
  /** The file's original name. */
  title: string;
  mime_type: string | null;
  /** Its bytes were never downloaded from the LFS server; it cannot be opened. */
  not_downloaded?: boolean;
}

// Loads overlap (opening a page, the panel becoming visible, a save that added
// a reference): only the newest request may write, or a slow older answer
// would replace a newer list that already holds the new Attachment.
let attachmentsRequest = 0;

export async function loadAttachments(uuid: string): Promise<void> {
  if (!app.activeVaultId || !uuid) return;
  const request = ++attachmentsRequest;
  try {
    const attachments = await invoke<AttachmentInfo[]>('attachment_list', {
      vaultId: app.activeVaultId,
      uuid,
    });
    if (request === attachmentsRequest) app.attachments = attachments;
  } catch (e) {
    console.error('Failed to load attachments:', e);
    if (request === attachmentsRequest) app.attachments = [];
  }
}

// ── Error handling ────────────────────────────────────────────────────────────

export function setError(msg: string) {
  app.error = msg;
  setTimeout(() => {
    app.error = null;
  }, 5000);
}

export function clearError() {
  app.error = null;
}
