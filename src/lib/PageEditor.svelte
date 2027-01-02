<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { mode } from 'mode-watcher';
  import { onMount, tick, untrack } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import ExternalChangeDialog from './ExternalChangeDialog.svelte';
  import MarkdownEditor from './MarkdownEditor.svelte';
  import { StateCache } from './markdown-editor-state.js';
  import EditorPickers from './EditorPickers.svelte';
  import { createPickerBridge } from './editor-pickers';
  import { EditorSelection } from '@codemirror/state';
  import type { EditorView } from '@codemirror/view';
  import { createUnknownObjectRefresher } from './object-refresh';
  import { attachPreviewClickHandler, attachTaskListClickHandler } from './wikilink-plugin';
  import { observeMermaid } from './mermaid-plugin';
  import { zoomable } from './zoom/zoomable';
  import { observeTables } from './markdown-tables';
  import { createRenderer } from './markdown/render';
  import { observeCode } from './markdown/lazy-highlight';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import {
    cursorKey,
    getCursorPositionFromOffset,
    restoreCursorPosition as resolveCursorPosition,
    scrollTopShowingCaret,
    type SavedCursorPosition,
  } from './cursor-position';
  import { h1TitleRange } from './h1-title';
  import { Button } from '#lib/components/ui/button/index.js';
  import Bold from '@lucide/svelte/icons/bold';
  import Italic from '@lucide/svelte/icons/italic';
  import Strikethrough from '@lucide/svelte/icons/strikethrough';
  import Code from '@lucide/svelte/icons/code';
  import Link from '@lucide/svelte/icons/link';
  import List from '@lucide/svelte/icons/list';
  import Quote from '@lucide/svelte/icons/quote';
  import { toggleBold, toggleItalic, toggleStrike, toggleCode, insertLink, toggleBullet, toggleQuote } from './markdown-format.js';
  import { createJumpHold, currentHeadingIndex, headingsFor, pairRenderedHeadings, type RenderedHeading } from './outline';
  import { setOutlineBridge } from './outline-bridge';
  import { createEditorAttachments, type DropIndicator } from './editor-attachments';
  import { buildPageDiffFile, decideExternalPageChange, loadPageDiffFile, logPageContentDiff, ownPageWrites, pageChangeKey, shouldIgnoreUnchangedPageChange, shouldSkipExternalPageChange } from './page-sync';
  import {
    app,
    activeVault,
    pageTitles,
    pageLikeUuid,
    openPage,
    openCerboObject,
    canOpenObject,
    createPage,
    savePage,
    updatePageTitle,
    loadAttachments,
    loadVaultObjects,
    extractTitle,
    onEditorLeave,
    onEditorModeToggle,
  } from './stores.svelte';
  import { toggleTaskListItemAtIndex } from './task-list';
  import { createAutosave } from './autosave';
  import { cerboLinks, linksChanged } from './cerbo-links';
  import { editorImages } from './editor-images';
  import { mentions } from './mentions';

  // Edits are written this long after the last one.
  const AUTOSAVE_DELAY_MS = 800;
  // How long a window close waits for the last save before the window goes.
  const CLOSE_SAVE_TIMEOUT_MS = 3000;
  // Outlives the Write/Preview toggle, which destroys the editor view: keeps the undo history.
  const stateCache = new StateCache();

  // ── Props ─────────────────────────────────────────────────────────────────────

  let {
    uuid,
    onSaving = (s: boolean) => {}
  }: {
    uuid: string;
    onSaving?: (s: boolean) => void;
  } = $props();

  import { isInputFocused, isModKey } from './hotkeys';

  // ── State ────────────────────────────────────────────────────────────────────

  let content = $state('');
  let baselineContent = $state('');
  let saving = $state(false);
  // Saves still running; `saving` stays set until the last one settles.
  let activeSaves = 0;
  let editorContainer = $state<HTMLElement | null>(null);
  // The page preview; it exists only while Preview is shown.
  let previewEl = $state<HTMLElement | null>(null);
  let showConflictPrompt = $state(false);
  let previewDiffFile = $state<ReturnType<typeof buildPageDiffFile> | null>(null);
  let lastConflictKey = '';
  // What the editor last wrote to the open page, so the change events of its
  // own saves do not ask.
  // Set while something is dragged over the editor: where the reference would go.
  let dropIndicator = $state<DropIndicator | null>(null);
  // A reference to a new Attachment was inserted; reload the panel after the next save.
  let attachmentsChanged = false;

  // Notify parent of saving state
  $effect(() => {
    onSaving(saving);
  });

  let isDirty = $derived(content !== baselineContent);

  // The toolbar shows a dot after the title while edits are unsaved or a save
  // runs (spec `desktop-window-toolbar`, "Save state in the toolbar").
  $effect(() => {
    app.pageUnsaved = isDirty || saving;
  });
  $effect(() => () => {
    app.pageUnsaved = false;
  });

  let loadedUuid = $state<string | null>(null);
  // Vault of `loadedUuid`, recorded when the page loads: on a vault switch the
  // position of the page being left belongs to the previous vault.
  let loadedVaultId: string | null = null;

  $effect(() => {
    const currentUuid = app.currentUuid;
    const externalContent = app.currentContent ?? '';

    if (!currentUuid) return;

    untrack(() => {
      if (currentUuid !== loadedUuid) {
        // The textarea still holds the page being left: store where editing it
        // ended, and write edits whose save was still waiting. A vault switch
        // flushed them through the leave hook, before the vault changed.
        void persistCursor(captureCursor());
        if (app.activeVaultId === loadedVaultId) void autosave.flush();
        loadedVaultId = app.activeVaultId;
        loadedUuid = currentUuid;
        // A page `newPage` just made: the watcher reports its creation late,
        // maybe after the user started typing its title. That file is ours, not
        // an outside change to ask about.
        if (app.selectTitleUuid === currentUuid) noteOwnWrite(currentUuid, externalContent);
        // A new page may name objects added since: let them ask again.
        unknownObjects.reset();
        baselineContent = externalContent;
        content = externalContent;
        showConflictPrompt = false;
      } else if (content === baselineContent && externalContent !== baselineContent) {
        // Same page, content updated externally (e.g. rename changed the H1), no local edits
        baselineContent = externalContent;
        content = externalContent;
      }
    });
  });

  onMount(() => {
    let unlisten: (() => void) | null = null;
    // A page changed outside the editor, named by vault and uuid: the
    // frontend never builds or parses object file paths.
    void listen<{ vaultId: string; uuid: string }>('page-file-changed', (event) => {
      const vault = activeVault();
      const currentUuid = app.currentUuid;
      if (!vault || event.payload.vaultId !== vault.id || !currentUuid) return;

      const conflictKey = pageChangeKey(event.payload.vaultId, event.payload.uuid);
      if (showConflictPrompt && conflictKey === lastConflictKey) return;

      const changedSlug = event.payload.uuid || null;
      const action = decideExternalPageChange({
        currentSlug: currentUuid,
        changedSlug,
        editorTab: app.editorTab,
        dirty: isDirty,
      });
      if (action === 'ignore') return;

      // A save still waiting on its timer would write the editor's text over
      // an outside change (the editor also schedules one when a page only
      // loads) before the user chose; the edits stay in the editor, and the
      // save is put back when the change turns out to be nothing new.
      const heldSave = autosave.cancel(currentUuid);
      const heldText = heldSave && isDirty ? content : null;
      const ownWriteBefore = ownPageWrites.get(conflictKey);
      const resumeSave = () => {
        if (heldSave && app.currentUuid === currentUuid) autosave.schedule(currentUuid, content, content !== baselineContent);
      };
      void (async () => {
        const nextContent = await invoke<string>('page_read', { uuid: currentUuid });
        // The person went on meanwhile. Edits made since were saved: what was
        // read is older than the file, and that save reports its own event.
        if (ownPageWrites.get(conflictKey) !== ownWriteBefore) return;
        // Another page or vault is open: its editor must not get this text, and
        // the save held above still has to happen.
        if (activeVault()?.id !== vault.id) return;
        if (app.currentUuid !== currentUuid || loadedUuid !== currentUuid) {
          if (heldText !== null) await persistPage(currentUuid, heldText);
          return;
        }
        if (shouldIgnoreUnchangedPageChange(content, nextContent)) {
          // The file already holds the editor's text: nothing left to save.
          app.currentContent = nextContent;
          baselineContent = nextContent;
          return;
        }
        if (shouldSkipExternalPageChange(conflictKey, nextContent, ownPageWrites.get(conflictKey) ?? null)) {
          resumeSave();
          return;
        }
        lastConflictKey = conflictKey;

        logPageContentDiff(`[page-change-diff] ${currentUuid}`, content, nextContent);

        // Asked again: an edit typed while the file was read is worth asking about.
        if (action === 'reload' && !isDirty) {
          await showDiskContent(currentUuid, nextContent);
          return;
        }

        // An edit typed while the file was read may have scheduled a save.
        autosave.cancel(currentUuid);
        showConflictPrompt = true;
        previewDiffFile = null;
      })();
    }).then((stop) => {
      unlisten = stop;
    });

    return () => {
      unlisten?.();
      unknownObjects.reset();
    };
  });

  // ── Editor ──────────────────────────────────────────────────────────

  // An Attachment the object list does not know yet (added by the CLI, an MCP
  // agent or an import while the app is open): reload the list, then give the
  // rendered images their file in place.
  const unknownObjects = createUnknownObjectRefresher({
    reload: () => loadVaultObjects(),
    // The preview renders from `app.vaultObjects`, so the reload redraws it.
    onReloaded: () => {},
  });

  // The write-mode editor (CodeMirror). Not `$state`: a proxied view breaks
  // CodeMirror's identity checks.
  let editorView: EditorView | undefined;
  // The link, emoji and mention pickers: the extension feeds `EditorPickers`.
  const pickers = createPickerBridge();
  // The Escape key of an open link picker belongs to the picker.
  const pickerOpen = () => editorView?.contentDOM.dataset.linkPicker === 'open';

  // The formatting buttons of Write mode; Mod-b and Mod-i are bound in the editor state.
  const formatButtons = [
    { id: 'bold', label: 'Bold', icon: Bold, run: toggleBold },
    { id: 'italic', label: 'Italic', icon: Italic, run: toggleItalic },
    { id: 'strike', label: 'Strikethrough', icon: Strikethrough, run: toggleStrike },
    { id: 'code', label: 'Inline code', icon: Code, run: toggleCode },
    { id: 'link', label: 'Link', icon: Link, run: insertLink },
    { id: 'bullet', label: 'Bulleted list', icon: List, run: toggleBullet },
    { id: 'quote', label: 'Quote', icon: Quote, run: toggleQuote },
  ];

  // ── Effects ──────────────────────────────────────────────────────────────────

  // Load content when uuid changes
  $effect(() => {
    // We only want to run this when 'uuid' changes, not when app.currentContent updates from auto-save
    const targetUuid = uuid;
    untrack(() => {
      const page = app.pages.find((p) => p.uuid === targetUuid);
      if (page) {
        content = app.currentContent ?? '';
      }

      // The preview starts at the top; the write view's scroll is restored with
      // the caret (see `restoreCursor`).
      void tick().then(() => {
        if (previewEl) previewEl.scrollTop = 0;
      });
    });
  });

  // Auto-save

  /** Write `value` to page `target`; when its H1 changed, update the page title too. */
  async function persistPage(target: string, value: string): Promise<void> {
    activeSaves += 1;
    saving = true;
    try {
      noteOwnWrite(target, value);
      const finalContent = await savePage(target, value);
      // The save failed and the error is shown: the edits stay unsaved.
      if (finalContent === undefined) return;
      // Only touch the editor when it still shows the page that was saved.
      if (target === loadedUuid) {
        app.currentContent = finalContent;
        baselineContent = finalContent;
        // If backend modified the content (e.g. prepended title), update the editor
        if (finalContent !== value) content = finalContent;
      }
      // The H1 changed: update the title after the write, so body edits made
      // with it are already on disk. A page that was left is not reopened.
      const extractedTitle = extractTitle(value);
      const savedPage = app.pages.find((p) => p.uuid === target);
      if (extractedTitle && savedPage && extractedTitle !== savedPage.title) {
        await updatePageTitle(target, extractedTitle, { reopen: target === loadedUuid });
      }
      // The panel lists the Attachments page.md links to, so it follows the save.
      if (attachmentsChanged && target === loadedUuid) {
        attachmentsChanged = false;
        await loadAttachments(target);
      }
    } catch (e) {
      app.error = String(e);
    } finally {
      activeSaves -= 1;
      saving = activeSaves > 0;
    }
  }

  const autosave = createAutosave<string>(AUTOSAVE_DELAY_MS, persistPage);

  $effect(() => {
    const value = content;
    untrack(() => {
      if (!loadedUuid) return;
      if (!value && !app.currentContent) return;
      autosave.schedule(loadedUuid, value, value !== baselineContent);
    });
  });

  // One renderer; the lookups are read at render time, so a change to the
  // pages, objects or prefixes shows up in the next render.
  const markdown = createRenderer({
    page: true,
    cerbo: {
      getPages: () => pageTitles(),
      getVaultObjects: () => app.vaultObjects,
      getVaultPath: () => activeVault()?.path,
      getSlug: () => uuid,
      getVaultId: () => app.activeVaultId,
      getPrefixes: () => app.prefixMap,
      onUnknownObject: (objectUuid) => unknownObjects.miss(objectUuid),
    },
  });

  // The preview's HTML: rendered once when it opens and again only when the
  // text or a lookup changes. In Write mode nothing is rendered.
  // It comes in pieces: a page of 137 KB set at once blocks the window for
  // about 200 ms, so a page that opens is put into the DOM a piece per frame.
  const PREVIEW_CHUNK_CHARS = 12_000;
  let previewChunks = $derived(app.editorTab === 'preview' ? markdown.renderChunks(content, PREVIEW_CHUNK_CHARS) : []);

  // A re-render replaces every block, and the off-screen ones (laid out lazily,
  // `content-visibility: auto`) fall back to their estimated height, which would
  // shift what the person is reading (a ticked task, a lookup that changed).
  // So the block at the top of the view and its offset are kept across it.
  let previewAnchor: { scroller: HTMLElement; index: number; offset: number } | null = null;

  $effect.pre(() => {
    void previewChunks;
    previewAnchor = null;
    const surface = untrack(() => previewEl);
    if (!surface?.isConnected) return;
    const scroller = scrollsItself(surface) ? surface : scrollParent(surface);
    if (!scroller) return;
    const top = scroller.getBoundingClientRect().top;
    const blocks = surface.children;
    for (let index = 0; index < blocks.length; index++) {
      const r = blocks[index].getBoundingClientRect();
      if (r.bottom > top + 1) {
        previewAnchor = { scroller, index, offset: r.top - top };
        return;
      }
    }
  });

  // Puts the pieces into the preview. A page that opens (the surface is empty
  // or shows another page) gets them a frame apart, so no frame is blocked for
  // long; a re-render of the open page replaces them at once, as the anchor
  // above expects.
  let previewShownFor: string | null | undefined = null;
  let previewShownHtml = '';
  let previewFrame = 0;
  $effect.pre(() => {
    const chunks = previewChunks;
    const surface = previewEl;
    const forPage = loadedUuid;
    untrack(() => {
      // The same HTML again (a lookup that changed nothing visible) leaves the
      // DOM alone, as an unchanged `{@html}` did.
      const html = chunks.join('');
      if (surface && surface.childElementCount > 0 && html === previewShownHtml && previewShownFor === forPage) return;
      cancelAnimationFrame(previewFrame);
      previewShownHtml = html;
      if (!surface) {
        previewShownFor = null;
        return;
      }
      const opening = previewShownFor !== forPage || surface.childElementCount === 0;
      previewShownFor = chunks.length ? forPage : null;
      if (!opening || chunks.length < 2) {
        surface.innerHTML = html;
        return;
      }
      surface.innerHTML = chunks[0];
      let next = 1;
      const step = () => {
        if (!surface.isConnected) return;
        surface.insertAdjacentHTML('beforeend', chunks[next++]);
        if (next < chunks.length) previewFrame = requestAnimationFrame(step);
      };
      previewFrame = requestAnimationFrame(step);
    });
  });

  $effect(() => {
    void previewChunks;
    const a = previewAnchor;
    previewAnchor = null;
    const surface = untrack(() => previewEl);
    if (!a || !surface || !a.scroller.isConnected) return;
    const block = surface.children[a.index];
    if (!block) return;
    const now = block.getBoundingClientRect().top - a.scroller.getBoundingClientRect().top;
    if (Math.abs(now - a.offset) > 0.5) a.scroller.scrollTop += now - a.offset;
  });

  // Draw mermaid diagrams in the preview, again as it re-renders.
  $effect(() => {
    if (!previewEl) return;
    return observeMermaid(previewEl);
  });

  // Tables scroll sideways when too wide and sort by a header click, again as it re-renders.
  $effect(() => {
    if (!previewEl) return;
    return observeTables(previewEl);
  });

  // Code blocks are coloured as they come near the view.
  $effect(() => {
    if (!previewEl) return;
    return observeCode(previewEl);
  });

  // Attach link click handlers via event delegation on the container
  $effect(() => {
    if (!previewEl) return;
    {
      const previewSurface = previewEl;
      console.debug('[page-editor] attach preview handler', {
        uuid,
        container: editorContainer,
        previewSurface,
      });
      if (!previewSurface) return;

      return attachPreviewClickHandler(previewSurface, {
        onNavigate: (title) => {
          const uuid = pageLikeUuid(title);
          if (uuid) void openCerboObject(uuid);
        },
        onCreate: (t) => createPage(t),
        onOpenAsset: (f) => invoke('attachment_open', {
          vaultId: app.activeVaultId,
          uuid,
          filename: f
        }),
        onResolveCerboLink: (linkUuid) => openCerboObject(linkUuid),
        onForeignCerboLink: (href) => {
          console.warn('[page-editor] link to another vault:', href);
          app.error = 'Links to other vaults cannot be opened yet.';
        }
      });
    }
  });

  // Drop and paste files or fragments into the editor (spec `editor-attachment-drop`).
  const attachments = createEditorAttachments({
      getContainer: () => editorContainer,
      getView: () => editorView,
      getPageKey: () => (app.activeVaultId && app.currentUuid ? `${app.activeVaultId}/${app.currentUuid}` : null),
      isActive: () => app.editorTab === 'write' && !!app.currentUuid,
      addPath: (srcPath) => invoke<string>('attachment_add', { uuid, srcPath }),
      addBytes: (name, bytes) =>
        invoke<string>('attachment_upload', bytes, {
          headers: { 'x-cerbo-filename': encodeURIComponent(name), 'x-cerbo-page': uuid },
        }),
      readClipboardPaths: () => invoke<string[]>('clipboard_file_paths'),
      addUrl: (url, fallbackName) => invoke<{ uuid: string; name: string }>('attachment_fetch', { url, fallbackName, pageUuid: uuid }),
      onInserted: () => {
        attachmentsChanged = true;
        // Lets the preview resolve the new image and the link picker offer it.
        void loadVaultObjects();
      },
      onError: (message) => {
        app.error = message;
      },
      onIndicator: (indicator) => {
        dropIndicator = indicator;
      },
    });

  // Cerbo links in the editor (design D3): styled from the object list, Ctrl/Cmd-click opens.
  // The page is saved before it is left.
  const links = cerboLinks({
    vaultId: () => app.activeVaultId,
    hasObject: (objectUuid) => canOpenObject(objectUuid),
    pageUuid: (title) => pageLikeUuid(title),
    open: async (objectUuid) => {
      await autosave.flush();
      await openCerboObject(objectUuid);
    },
  });
  const images = editorImages({
    lookups: () => ({ vaultId: app.activeVaultId, objects: app.vaultObjects, vaultPath: activeVault()?.path, slug: uuid }),
    onUnknownObject: (objectUuid) => unknownObjects.miss(objectUuid),
  });
  const editorExtensions = [pickers.extension, attachments.extension, links, images, mentions(() => app.prefixMap)];

  // A change to the pages or objects redraws the link styling.
  $effect(() => {
    const view = editorView;
    // Read here so the effect reruns when a title or an object changes.
    void app.pages.map((p) => `${p.uuid}:${p.title}`).join('\n');
    void app.vaultObjects.map((o) => o.uuid).join('\n');
    void app.views.length;
    void app.prefixMap;
    if (view) view.dispatch({ effects: linksChanged.of(null) });
  });

  // Start the native drop listener (the handlers themselves are an extension of the view).
  $effect(() => attachments.start());

  $effect(() => {
    if (!previewEl) return;
    {
      const previewSurface = previewEl;
      console.debug('[page-editor] attach task-list handler', {
        uuid,
        hasContainer: !!editorContainer,
        previewSurface,
      });
      if (!previewSurface) return;

      return attachTaskListClickHandler(previewSurface, {
        onToggleTask: (index, checked) => {
          console.debug('[page-editor] toggle request', {
            uuid,
            index,
            checked,
            contentPreview: content.slice(0, 120),
          });
          const updated = toggleTaskListItemAtIndex(content, index, checked);
          if (updated === null) return;
          console.debug('[page-editor] toggle applied', {
            uuid,
            index,
            checked,
            before: content,
            after: updated,
          });
          autosave.cancel();
          content = updated;
          app.currentContent = updated;
          void savePage(uuid, updated).then((finalContent) => {
            if (finalContent && finalContent !== updated) {
              console.debug('[page-editor] toggle save normalized content', {
                uuid,
                index,
                checked,
                finalContent,
              });
              content = finalContent;
              app.currentContent = finalContent;
            }
          }).catch((e) => {
            console.error('[page-editor] toggle save failed', e);
            app.error = String(e);
          });
        },
      });
    }
  });

  // ── Caret and scroll (spec `editor-position-restore`) ───────────────────────

  interface CursorSnapshot {
    vaultId: string;
    uuid: string;
    position: Required<SavedCursorPosition>;
  }

  // Positions saved in this window, so entering write mode right after leaving
  // it does not race the save on its way to `cursor.toml`.
  const cursorCache = new Map<string, SavedCursorPosition>();
  // The page whose position has been restored into the textarea. Until then
  // the selection is not the user's, so nothing is saved. Also exposed as
  // `data-caret-restored` for the e2e tests.
  let restoredUuid = $state<string | null>(null);
  let restoreToken = 0;
  let cursorSaveTimer: ReturnType<typeof setTimeout> | null = null;

  function editorScroller(): HTMLElement | null {
    return editorView?.scrollDOM ?? null;
  }

  /** Scroll offset that puts the line holding `offset` at the top of the editor. */
  function scrollTopOfOffset(view: EditorView, offset: number): number {
    return view.lineBlockAt(offset).top + view.documentPadding.top;
  }

  /** Where editing the loaded page stands now; null outside a write session. */
  function captureCursor(): CursorSnapshot | null {
    const view = editorView;
    if (app.editorTab !== 'write' || !view || !loadedVaultId || !loadedUuid || restoredUuid !== loadedUuid) {
      return null;
    }
    const { line, column } = getCursorPositionFromOffset(view.state.doc.toString(), view.state.selection.main.head);
    const scrollTop = view.scrollDOM.scrollTop;
    return { vaultId: loadedVaultId, uuid: loadedUuid, position: { line, column, scrollTop } };
  }

  async function persistCursor(snapshot: CursorSnapshot | null) {
    if (cursorSaveTimer) clearTimeout(cursorSaveTimer);
    cursorSaveTimer = null;
    if (!snapshot) return;
    const { vaultId, uuid: pageUuid, position } = snapshot;
    cursorCache.set(cursorKey(vaultId, pageUuid), position);
    try {
      await invoke('cursor_position_save', { vaultId, uuid: pageUuid, ...position });
    } catch (e) {
      console.error('Failed to save the cursor position:', e);
    }
  }

  function saveCursorPosition() {
    return persistCursor(captureCursor());
  }

  async function loadCursor(vaultId: string, pageUuid: string): Promise<SavedCursorPosition | null> {
    const cached = cursorCache.get(cursorKey(vaultId, pageUuid));
    if (cached) return cached;
    try {
      return await invoke<SavedCursorPosition | null>('cursor_position_load', { vaultId, uuid: pageUuid });
    } catch (e) {
      console.error('Failed to load the cursor position:', e);
      return null;
    }
  }

  async function restoreCursor(pageUuid: string, token: number) {
    const vaultId = loadedVaultId;
    const saved = vaultId ? await loadCursor(vaultId, pageUuid) : null;

    await tick();
    // CodeMirror measures its lines in an animation frame after the text lands;
    // wait two frames so the scroll height is final.
    for (let i = 0; i < 2; i += 1) await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    if (token !== restoreToken) return;
    const view = editorView;
    if (!view) return;
    const text = view.state.doc.toString();

    // A page `newPage` just made: select its title, so typing names it.
    const title = app.selectTitleUuid === pageUuid ? h1TitleRange(text) : null;
    if (app.selectTitleUuid === pageUuid) app.selectTitleUuid = null;
    view.focus();
    if (title) {
      view.dispatch({ selection: EditorSelection.range(title[0], title[1]) });
    } else {
      const target = resolveCursorPosition(text, saved);
      view.dispatch({ selection: EditorSelection.cursor(target.offset) });
      const scroller = view.scrollDOM;
      scroller.scrollTop = target.scrollTop === 'end' ? scroller.scrollHeight : target.scrollTop;
      // The caret was placed without scrolling; the stored offset may no longer
      // show its line (window or font size changed, lines added above it).
      scroller.scrollTop = scrollTopShowingCaret(
        scroller.scrollTop,
        scroller.clientHeight,
        scrollTopOfOffset(view, target.offset),
        view.defaultLineHeight,
      );
      // CodeMirror measures the lines it has just drawn and may move the scroll
      // to keep what it shows in place; the restored offset wins for two frames.
      const wanted = scroller.scrollTop;
      for (let i = 0; i < 2; i += 1) {
        await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
        if (token !== restoreToken) return;
        if (Math.abs(scroller.scrollTop - wanted) > 1) scroller.scrollTop = wanted;
      }
    }
    // Loading the page is not an edit: drop a save it armed.
    if (cursorSaveTimer) clearTimeout(cursorSaveTimer);
    cursorSaveTimer = null;
    restoredUuid = pageUuid;
  }

  // Entering write mode, or opening another page while in it, restores the caret.
  $effect(() => {
    const tab = app.editorTab;
    const pageUuid = loadedUuid;
    restoredUuid = null;
    const token = ++restoreToken;
    if (tab !== 'write' || !pageUuid) return;
    untrack(() => void restoreCursor(pageUuid, token));
  });

  // Also save 1 s after the last edit, so a crash loses little. Content set by
  // a page load lands before the restore and arms nothing, so pages that were
  // only viewed get no entry.
  $effect(() => {
    void content;
    untrack(() => {
      if (app.editorTab !== 'write' || !loadedUuid || restoredUuid !== loadedUuid) return;
      if (cursorSaveTimer) clearTimeout(cursorSaveTimer);
      cursorSaveTimer = setTimeout(() => void saveCursorPosition(), 1000);
    });
  });

  // ── Outline (spec `desktop-outline-panel`) ─────────────────────────────────

  // The Outline reads the live text, so it follows typing without a save.
  $effect(() => {
    app.pageText = content;
    app.pageTextUuid = loadedUuid;
  });
  $effect(() => () => {
    app.pageText = '';
    app.pageTextUuid = null;
    app.outlineCurrent = -1;
  });

  /** The rendered headings of the preview, in document order. */
  function previewHeadings(): HTMLElement[] {
    const surface = previewEl;
    return surface ? Array.from(surface.querySelectorAll<HTMLElement>('h1, h2, h3, h4, h5, h6')) : [];
  }

  /** Level and text of rendered headings, for pairing them with the parsed ones. */
  function renderedInfo(els: HTMLElement[]): RenderedHeading[] {
    return els.map((el) => ({ level: Number(el.tagName.slice(1)), text: el.textContent ?? '' }));
  }

  /** The nearest ancestor of `el` that scrolls, or null. */
  function scrollsItself(el: HTMLElement): boolean {
    const overflowY = getComputedStyle(el).overflowY;
    return (overflowY === 'auto' || overflowY === 'scroll') && el.scrollHeight > el.clientHeight;
  }

  function scrollParent(el: HTMLElement): HTMLElement | null {
    for (let node = el.parentElement; node; node = node.parentElement) {
      const overflowY = getComputedStyle(node).overflowY;
      if ((overflowY === 'auto' || overflowY === 'scroll') && node.scrollHeight > node.clientHeight) return node;
    }
    return null;
  }

  const jumpHold = createJumpHold();
  // Where the jump left its scroller once the scroll settled. A later scroll
  // away from there that no wheel, key or pointer event announced (a script,
  // an anchor, an assistive tool) is the user's too and ends the hold.
  let jumpSettled: { scroller: Element; top: number } | null = null;

  function settleJump(find: () => Element | null) {
    jumpSettled = null;
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        const scroller = find();
        if (scroller) jumpSettled = { scroller, top: scroller.scrollTop };
      }),
    );
  }

  /** Scroll so heading `index` is at the top; in edit mode the cursor moves there too. */
  function jumpToHeading(index: number) {
    const headings = headingsFor(content);
    const heading = headings[index];
    if (!heading) return;
    // The jump wins over any measurement still pending: it would be taken
    // before the scroll settled, or on a page too short to scroll at all.
    if (outlineTimer) clearTimeout(outlineTimer);
    outlineTimer = null;
    jumpHold.hold(index);
    app.outlineCurrent = index;
    if (app.editorTab === 'preview') {
      const rendered = previewHeadings();
      // Equal counts pair by position; a mismatch (raw HTML headings) pairs by level and text.
      const pair = pairRenderedHeadings(headings, renderedInfo(rendered)).find((p) => p.heading === index);
      if (pair) {
        const target = rendered[pair.rendered];
        target.scrollIntoView({ block: 'start' });
        settleJump(() => scrollParent(target));
      }
      return;
    }
    const view = editorView;
    if (!view) return;
    view.focus();
    view.dispatch({ selection: EditorSelection.cursor(heading.offset) });
    view.scrollDOM.scrollTop = scrollTopOfOffset(view, heading.offset);
    settleJump(() => view.scrollDOM);
  }

  /** The heading whose section holds the top of the visible editor area. */
  function topHeadingIndex(): number {
    const headings = headingsFor(content);
    if (headings.length === 0) return -1;
    if (app.editorTab === 'preview') {
      const rendered = previewHeadings();
      const pairs = pairRenderedHeadings(headings, renderedInfo(rendered));
      if (pairs.length === 0) return -1;
      const scroller = scrollParent(rendered[pairs[0].rendered]);
      const edge = scroller ? scroller.getBoundingClientRect().top : 0;
      const found = currentHeadingIndex(
        pairs.length,
        (i) => rendered[pairs[i].rendered].getBoundingClientRect().top - edge,
        8,
      );
      return found < 0 ? -1 : pairs[found].heading;
    }
    const view = editorView;
    if (!view) return -1;
    return currentHeadingIndex(headings.length, (i) => view.lineBlockAt(headings[i].offset).top, view.scrollDOM.scrollTop + 4);
  }

  // Measuring a long page is not free: while the Outline is selected, one
  // update runs shortly after the last scroll or edit.
  const OUTLINE_CURRENT_DELAY_MS = 120;
  let outlineTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleOutlineCurrent() {
    if (app.rightPanelTab !== 'outline' || outlineTimer) return;
    outlineTimer = setTimeout(() => {
      outlineTimer = null;
      app.outlineCurrent = app.rightPanelTab === 'outline' ? jumpHold.resolve(topHeadingIndex()) : -1;
    }, OUTLINE_CURRENT_DELAY_MS);
  }

  $effect(() => {
    const container = editorContainer;
    if (!container) return;
    // `scroll` does not bubble; capture sees the editor's and the preview's own scrollers.
    const onScroll = (e: Event) => {
      const settled = jumpSettled;
      if (settled && e.target === settled.scroller && Math.abs(settled.scroller.scrollTop - settled.top) > 2) {
        jumpHold.release();
        jumpSettled = null;
      }
      scheduleOutlineCurrent();
    };
    container.addEventListener('scroll', onScroll, true);
    // The user taking over (wheel, touch, scrollbar, keys) ends a jump's hold.
    const onUser = () => {
      jumpHold.release();
      scheduleOutlineCurrent();
    };
    const userEvents = ['wheel', 'touchmove', 'pointerdown', 'keydown'] as const;
    for (const type of userEvents) container.addEventListener(type, onUser, { capture: true, passive: true });
    const removeBridge = setOutlineBridge({ jumpTo: jumpToHeading });
    return () => {
      container.removeEventListener('scroll', onScroll, true);
      for (const type of userEvents) container.removeEventListener(type, onUser, true);
      removeBridge();
      if (outlineTimer) clearTimeout(outlineTimer);
      outlineTimer = null;
    };
  });

  // The tab opened, the text changed or the mode switched: mark again.
  $effect(() => {
    app.rightPanelTab;
    app.editorTab;
    void content;
    void loadedUuid;
    untrack(() => {
      jumpHold.release();
      scheduleOutlineCurrent();
    });
  });

  onMount(() => {
    // Leaving the page without a page change (vault switch, quit): write the
    // edits still waiting for their save, and where editing ended.
    const leave = async () => {
      const cursorSaved = saveCursorPosition();
      // An effect schedules the save of an edit: let it run for one made just
      // now, or the flush finds nothing and the save comes after the vault changed.
      await tick();
      await Promise.all([autosave.flush(), cursorSaved]);
    };
    const stopLeaveHook = onEditorLeave(leave);
    // Closing the window by the window manager (the app's own quit runs the
    // leave hook). Bounded, so a stuck save never keeps the window open.
    let stopCloseListener: (() => void) | null = null;
    let disposed = false;
    void getCurrentWindow()
      .onCloseRequested(async () => {
        await Promise.race([leave(), new Promise((resolve) => setTimeout(resolve, CLOSE_SAVE_TIMEOUT_MS))]);
      })
      .then((stop) => {
        if (disposed) stop();
        else stopCloseListener = stop;
      })
      .catch((e) => console.error('Failed to watch window close:', e));
    return () => {
      disposed = true;
      stopLeaveHook();
      stopCloseListener?.();
      if (cursorSaveTimer) clearTimeout(cursorSaveTimer);
    };
  });

  // Handle 'i' and 'Esc' keys for mode switching
  $effect(() => {
    function handleKeydown(e: KeyboardEvent) {
      // Ignore if modal is open
      if (app.showSearch || app.showExitPrompt || app.showSparqlConsole) return;

      const modI = isModKey(e, 'i');

      if (isInputFocused()) {
        // If in editor, only handle Escape to switch to preview
        if (e.key === 'Escape' && app.editorTab === 'write') {
          // An open link picker takes Escape for itself.
          if (pickerOpen()) return;
          e.preventDefault();
          e.stopPropagation();
          void saveCursorPosition();
          app.editorTab = 'preview';
          editorView?.contentDOM.blur();
        }
        return;
      }

      // Enter edit mode: 'i' or 'Ctrl+I'
      if ((e.key === 'i' || modI) && app.editorTab === 'preview') {
        e.preventDefault();
        app.editorTab = 'write';
      }
    }

    // Use capture phase to ensure we get the event before the editor or others consume it
    window.addEventListener('keydown', handleKeydown, true);
    return () => window.removeEventListener('keydown', handleKeydown, true);
  });

  function toggleMode() {
    // Capture before the switch: the write view is rebuilt on the tab change.
    if (app.editorTab === 'write') void saveCursorPosition();
    app.editorTab = app.editorTab === 'write' ? 'preview' : 'write';
  }

  /**
   * A double click on the rendered page enters write mode, like `i`. Links,
   * buttons, inputs (task checkboxes) and other controls keep their own double
   * click; the word selection the double click made is dropped.
   */
  function handlePreviewDblClick(e: MouseEvent) {
    if (app.editorTab !== 'preview') return;
    const target = e.target as Element | null;
    if (!target?.closest('[data-testid="page-preview"]')) return;
    if (target.closest('a, button, input, select, textarea, label, [contenteditable="true"], [role="button"], [role="columnheader"]')) return;
    e.preventDefault();
    window.getSelection()?.removeAllRanges();
    app.editorTab = 'write';
  }

  // A listener rather than `ondblclick`: the container is no control itself,
  // the keyboard way in is `i`.
  $effect(() => {
    const el = editorContainer;
    if (!el) return;
    el.addEventListener('dblclick', handlePreviewDblClick);
    return () => el.removeEventListener('dblclick', handlePreviewDblClick);
  });

  // `Ctrl+E` and the toolbar toggle switch mode through the store; route them
  // here so the caret is stored before the write view goes away.
  $effect(() => onEditorModeToggle(toggleMode));

  async function loadCurrentPageFromDisk() {
    const vault = activeVault();
    if (!vault || !app.currentUuid) return;

    const nextContent = await invoke<string>('page_read', { uuid: app.currentUuid });
    logPageContentDiff(`[page-change-diff] ${app.currentUuid}`, content, nextContent);
    showConflictPrompt = false;
    previewDiffFile = null;
    lastConflictKey = '';
    await showDiskContent(app.currentUuid, nextContent);
  }

  /**
   * Show the page's text as read from its file. The save the editor schedules
   * for every new text is dropped: writing the file's own text back would only
   * touch the object again (its metadata too) after a sync or an agent's edit.
   */
  async function showDiskContent(target: string, diskContent: string) {
    app.currentContent = diskContent;
    baselineContent = diskContent;
    content = diskContent;
    await tick();
    if (content === baselineContent) autosave.cancel(target);
  }

  async function previewCurrentPageDiff() {
    const vault = activeVault();
    if (!vault || !app.currentUuid) return;

    previewDiffFile = await loadPageDiffFile(
      () => invoke<string>('page_read', { uuid: app.currentUuid! }),
      content,
    );
  }

  function noteOwnWrite(target: string, value: string) {
    const vault = activeVault();
    if (!vault) return;
    const key = pageChangeKey(vault.id, target);
    ownPageWrites.set(key, { key, content: value });
  }

  async function overwriteCurrentPage() {
    showConflictPrompt = false;
    previewDiffFile = null;
    lastConflictKey = '';
    // As the autosave does: the page then counts as saved, and the next outside
    // change does not ask about edits that are in the file already.
    await persistPage(uuid, content);
  }
</script>

<div
  class="page-editor"
  class:write-mode={app.editorTab === 'write'}
  data-caret-restored={restoredUuid ?? ''}
  data-quote-source="page"
  data-page={uuid}
  bind:this={editorContainer}
>

  {#if app.editorTab === 'preview'}
    <div class="page-preview" data-testid="page-preview" bind:this={previewEl} use:zoomable></div>
  {:else}
    <div class="format-toolbar" role="toolbar" aria-label="Formatting" data-testid="page-format-toolbar">
      {#each formatButtons as b (b.id)}
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={b.label}
          title={b.label}
          data-testid={`page-editor-${b.id}`}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => {
            if (editorView) {
              b.run(editorView);
              editorView.focus();
            }
          }}
        >
          <b.icon />
        </Button>
      {/each}
    </div>
    <MarkdownEditor
      cache={stateCache}
      pageKey={loadedUuid ?? uuid}
      bind:value={content}
      theme={mode.current === 'dark' ? 'dark' : 'light'}
      extensions={editorExtensions}
      onready={(view) => (editorView = view)}
    />
    <EditorPickers
      bridge={pickers}
      getVaultObjects={() => app.vaultObjects}
      getPagePaths={() => app.pages}
      getPrefixes={() => app.prefixMap ?? {}}
    />
  {/if}

  {#if dropIndicator}
    <div class="drop-target" aria-hidden="true"></div>
    {#if dropIndicator.height > 0}
      <div
        class="drop-caret"
        aria-hidden="true"
        style:left="{dropIndicator.left}px"
        style:top="{dropIndicator.top}px"
        style:height="{dropIndicator.height}px"
      ></div>
    {/if}
  {/if}

  {#if showConflictPrompt}
    <ExternalChangeDialog
      onLoad={loadCurrentPageFromDisk}
      onOverwrite={overwriteCurrentPage}
      onPreview={previewCurrentPageDiff}
      diffFile={previewDiffFile}
    />
  {/if}
</div>

<style>
  .page-editor {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--bg);
    position: relative;
    overflow: hidden;
    isolation: isolate;
  }

  .page-editor.write-mode {
    background: var(--bg);
  }

  .page-editor.write-mode::before {
    content: '';
    position: absolute;
    inset: 0;
    background-image:
      radial-gradient(circle at 1px 1px, color-mix(in oklab, var(--muted-foreground) 16%, transparent) 1px, transparent 0),
      radial-gradient(circle at 50% 50%, color-mix(in oklab, var(--muted-foreground) 12%, transparent) 1px, transparent 0);
    background-size: 16px 16px, 16px 16px;
    background-position: -1px -1px, 7px 7px;
    opacity: 0.62;
    pointer-events: none;
    z-index: 0;
  }

  .page-editor > * {
    position: relative;
    z-index: 1;
  }



  /* Drop feedback: the editor outlined, a caret where the reference goes. */
  .page-editor > .drop-target {
    position: absolute;
    inset: 0;
    border: 2px dashed var(--primary);
    border-radius: var(--radius);
    background: color-mix(in oklab, var(--primary) 6%, transparent);
    pointer-events: none;
    z-index: 50;
  }

  .page-editor > .drop-caret {
    position: absolute;
    width: 2px;
    background: var(--primary);
    pointer-events: none;
    z-index: 51;
  }



  .format-toolbar {
    display: flex;
    gap: 0.125rem;
    padding: 0.25rem 0.75rem;
    overflow-x: auto;
    flex: 0 0 auto;
  }

  .page-editor :global(.markdown-editor) {
    flex: 1;
    min-height: 0;
  }

  .page-editor :global(.page-preview) {
    height: 100%;
    overflow-y: auto;
    background: transparent;
  }

  /* WebKit lays out and paints only the top-level blocks near the view
     (design D5). Mermaid diagrams are left out: SVG text misbehaves in it. */
  .page-editor :global(.page-preview > :not(.mermaid-diagram)) {
    content-visibility: auto;
    contain-intrinsic-size: auto 2em;
  }

  .page-editor :global(.page-preview ul.contains-task-list),
  .page-editor :global(.page-preview ul.task-list-item) {
    list-style: none;
    padding-left: 1.4em;
  }

  .page-editor :global(.page-preview input.task-list-checkbox) {
    width: 1.1em;
    height: 1.1em;
    margin: 0 0.5em 0 0;
    vertical-align: text-bottom;
    flex: 0 0 auto;
    transform: translateY(0.02em);
  }

  :global(.page-preview a.wikilink) {
    color: var(--primary);
    text-decoration: none;
    border-bottom: 1px dashed var(--primary);
  }

  :global(.page-preview a.wikilink-broken) {
    color: #dc2626;
    border-bottom-color: #dc2626;
  }

  /* An attachment whose bytes were never downloaded (LFS): a muted box in
     place of the image, a muted link; never the pointer as content. */
  :global(.page-preview span.cerbo-not-downloaded) {
    display: inline-block;
    padding: 0.4em 0.75em;
    border: 1px dashed var(--border);
    border-radius: var(--radius);
    color: var(--muted-foreground);
    font-size: 0.9em;
    cursor: help;
  }

  :global(.page-preview a.cerbo-not-downloaded) {
    color: var(--muted-foreground);
    text-decoration: underline dotted;
  }

  /* Mentions are typed text, not links: a tint and a dotted underline, no link colour. */
  :global(.page-preview span.mention) {
    color: var(--fg);
    background: color-mix(in oklab, var(--primary) 12%, transparent);
    border-bottom: 1px dotted var(--primary);
    border-radius: calc(var(--radius) / 2);
    padding: 0 0.15em;
    cursor: help;
  }

  :global(.page-preview span.mention:hover) {
    background: color-mix(in oklab, var(--primary) 22%, transparent);
  }

  /* Unknown prefix: same red as a broken wikilink. */
  :global(.page-preview span.mention.unresolved) {
    background: color-mix(in oklab, #dc2626 10%, transparent);
    border-bottom: none;
    text-decoration: underline wavy #dc2626;
    text-decoration-thickness: 1px;
    text-underline-offset: 0.2em;
  }
</style>
