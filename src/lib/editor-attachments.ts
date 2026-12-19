/**
 * Drop and paste into the page editor (spec `editor-attachment-drop`, design
 * Decision 4). One pipeline for every source:
 *
 * - OS file drops arrive as Tauri drag-drop events with absolute paths, which
 *   Rust copies directly (`attachment_add`); no bytes cross IPC.
 * - Fragment drops (image, HTML, text from another window) arrive as HTML5
 *   `drop` events; their bytes are uploaded raw (`attachment_upload`). An
 *   image dragged out of a web page with no file attached is downloaded by
 *   URL (`attachment_fetch`), as is a web URL that a native drop reports as a
 *   path (wry on Linux turns every `text/uri-list` entry into one).
 * - Pastes use the same two commands: copied files by path, image data by bytes.
 *   A pasted bare path list asks Rust for the clipboard's files
 *   (`clipboard_file_paths`) in case the webview hid the file types.
 *
 * Each stored Attachment gets a `![name](cerbo:///<uuid>)` (images) or
 * `[name](cerbo:///<uuid>)` reference at the drop point or caret, inserted with
 * one `dispatch` on the CodeMirror view (one undo step; design D8). Fragment
 * drops and pastes reach the pipeline through `EditorView.domEventHandlers`;
 * the drop point is `view.posAtCoords`, the drop caret `view.coordsAtPos`. A
 * failed copy is reported and inserts nothing. The pure parts live in
 * `attachment-drop.ts`.
 */

import { EditorSelection, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import {
  attachmentReference,
  baseName,
  classifyDrop,
  classifyPaste,
  decodeDataUrl,
  dropPositionToClient,
  fragmentName,
  isWebUrl,
  looksLikeCopiedPaths,
  nativeDropSource,
  rebaseRange,
  type DropContent,
} from './attachment-drop';

/** Where the drop indicator is drawn, relative to the editor container. */
export interface DropIndicator {
  left: number;
  top: number;
  height: number;
}

export interface EditorAttachmentOptions {
  /** The element the drop indicator is positioned in. */
  getContainer: () => HTMLElement | null;
  /** The CodeMirror view, when mounted. */
  getView: () => EditorView | null | undefined;
  /** Identifies the open page; a reference is only inserted into the page it was dropped on. */
  getPageKey: () => string | null;
  /** True while the editor is in write mode with a page open. */
  isActive: () => boolean;
  /** Copy a file into the vault by path; resolves to the new object's UUID. */
  addPath: (path: string) => Promise<string>;
  /** Store bytes as a new Attachment; resolves to the new object's UUID. */
  addBytes: (name: string, bytes: Uint8Array) => Promise<string>;
  /**
   * Download a web URL as a new Attachment, named after the URL or else
   * `fallbackName`; resolves to its UUID and file name.
   */
  addUrl: (url: string, fallbackName: string) => Promise<StoredAttachment>;
  /** Local paths of files copied in a file manager, read natively (empty if none). */
  readClipboardPaths: () => Promise<string[]>;
  /** Called after references were inserted. */
  onInserted: () => void;
  /** Called with a message naming each file that could not be stored. */
  onError: (message: string) => void;
  /** Show (or with null, hide) the drop indicator. */
  onIndicator: (indicator: DropIndicator | null) => void;
}

/** A stored Attachment: its object UUID and the file name it was stored under. */
export interface StoredAttachment {
  uuid: string;
  name: string;
}

/** One thing to store: its name (for messages) and how to store it. */
export interface PendingAttachment {
  name: string;
  store: () => Promise<StoredAttachment>;
}

/** Where references go: a range of the document as it was when taken. */
export interface InsertionPoint {
  start: number;
  end: number;
  /** The document text when the range was taken. */
  value: string;
}

// ── Insertion ────────────────────────────────────────────────────────────────

export interface StoreAndInsertDeps {
  /** The document text, or null when the editor is gone. */
  getText: () => string | null;
  /** The current selection as offsets. */
  getSelection: () => { start: number; end: number };
  getPageKey: () => string | null;
  /** True once the editor was torn down. */
  isDisposed: () => boolean;
  insert: (start: number, end: number, text: string) => void;
  onInserted: () => void;
  onError: (message: string) => void;
}

/**
 * Store each item in order, then insert the references of those that
 * succeeded at `point`, moved past whatever was typed or inserted meanwhile
 * (or at the caret when that edit touched it). A failed item is reported by
 * name and adds no reference; nothing is inserted when the page changed.
 */
export async function storeAndInsert(
  items: PendingAttachment[],
  point: InsertionPoint | null,
  deps: StoreAndInsertDeps,
): Promise<void> {
  if (!items.length) return;
  const pageKey = deps.getPageKey();
  const references: string[] = [];
  const errors: string[] = [];
  for (const item of items) {
    try {
      const stored = await item.store();
      references.push(attachmentReference(stored.name, stored.uuid));
    } catch (e) {
      errors.push(`Could not attach ${item.name}: ${e instanceof Error ? e.message : String(e)}`);
    }
  }

  const text = deps.getText();
  if (references.length) {
    if (deps.isDisposed() || text === null || deps.getPageKey() !== pageKey) {
      errors.push(`Stored ${references.length} attachment(s), but the page changed before they could be linked`);
    } else {
      const range = point ? rebaseRange(point.value, text, point) : null;
      const selection = deps.getSelection();
      deps.insert(range?.start ?? selection.start, range?.end ?? selection.end, references.join('\n'));
      deps.onInserted();
    }
  }
  if (errors.length) deps.onError(errors.join('\n'));
}

/** Replace `start..end` with `text` in one transaction, caret after it. */
export function insertIntoView(view: EditorView, start: number, end: number, text: string, userEvent: string) {
  const length = view.state.doc.length;
  start = Math.max(0, Math.min(start, length));
  end = Math.max(start, Math.min(end, length));
  view.dispatch({
    changes: { from: start, to: end, insert: text },
    selection: EditorSelection.cursor(start + text.length),
    scrollIntoView: true,
    userEvent,
  });
  view.focus();
}

/** Offset and caret rectangle (viewport pixels) under a client point, null outside the text area. */
export function viewHitTest(
  view: EditorView,
  x: number,
  y: number,
): { offset: number; rect: { left: number; top: number; height: number } } | null {
  if (!isOverView(view, x, y)) return null;
  const offset = view.posAtCoords({ x, y });
  if (offset === null) return null;
  const c = view.coordsAtPos(offset);
  if (!c) return null;
  return { offset, rect: { left: c.left, top: c.top, height: c.bottom - c.top } };
}

function isOverView(view: EditorView, x: number, y: number): boolean {
  const box = view.scrollDOM.getBoundingClientRect();
  return x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
}

// ── Wiring ───────────────────────────────────────────────────────────────────

export interface EditorAttachments {
  /** CodeMirror extension: the drop and paste handlers. Add it to every editor state. */
  extension: Extension;
  /** Start the native drag-drop listener and the in-app drag tracking; returns the cleanup. */
  start: () => () => void;
}

/** Drop and paste handling for the page editor. */
export function createEditorAttachments(options: EditorAttachmentOptions): EditorAttachments {
  let disposed = false;
  let internalDrag = false;
  let frame = 0;

  function hideIndicator() {
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
    options.onIndicator(null);
  }

  /** Draw the indicator at the would-be insertion point, at most once a frame. */
  function showIndicatorAt(x: number, y: number) {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      const view = options.getView();
      if (!view) return;
      const hit = viewHitTest(view, x, y);
      const container = options.getContainer();
      if (!container) return;
      const origin = container.getBoundingClientRect();
      if (hit) {
        options.onIndicator({ left: hit.rect.left - origin.left, top: hit.rect.top - origin.top, height: hit.rect.height });
      } else {
        // Over the editor but not over text: the reference goes at the caret.
        const area = view.scrollDOM.getBoundingClientRect();
        options.onIndicator({ left: area.left - origin.left, top: area.top - origin.top, height: 0 });
      }
    });
  }

  function storeAndInsertHere(items: PendingAttachment[], point: InsertionPoint | null, userEvent: string) {
    return storeAndInsert(items, point, {
      getText: () => options.getView()?.state.doc.toString() ?? null,
      getSelection: () => {
        const main = options.getView()?.state.selection.main;
        return { start: main?.from ?? 0, end: main?.to ?? 0 };
      },
      getPageKey: options.getPageKey,
      isDisposed: () => disposed,
      insert: (start, end, text) => {
        const view = options.getView();
        if (view) insertIntoView(view, start, end, text, userEvent);
      },
      onInserted: options.onInserted,
      onError: options.onError,
    });
  }

  /** Insertion point at `offset`, or at the current selection without one. */
  function pointAt(view: EditorView, offset?: number): InsertionPoint {
    const value = view.state.doc.toString();
    if (offset !== undefined) return { start: offset, end: offset, value };
    const main = view.state.selection.main;
    return { start: main.from, end: main.to, value };
  }

  function pendingFromContent(content: DropContent, prefix: string): PendingAttachment[] {
    const now = new Date();
    const bytes = (name: string, data: () => Promise<Uint8Array>): PendingAttachment => ({
      name,
      store: async () => ({ uuid: await options.addBytes(name, await data()), name }),
    });
    const url = (href: string): PendingAttachment => {
      if (isWebUrl(href)) return { name: href, store: () => options.addUrl(href, fragmentName(undefined, '', prefix, now)) };
      // A `data:` image inside the dragged HTML: its bytes are right here.
      const data = decodeDataUrl(href);
      const name = fragmentName(undefined, data?.mime ?? '', prefix, now);
      return {
        name,
        store: async () => {
          if (!data) throw new Error('unreadable data URL');
          return { uuid: await options.addBytes(name, data.bytes), name };
        },
      };
    };
    switch (content.kind) {
      case 'paths':
        return content.paths.map((path) => {
          switch (nativeDropSource(path)) {
            case 'path':
              return { name: baseName(path), store: async () => ({ uuid: await options.addPath(path), name: baseName(path) }) };
            case 'url':
              return url(path);
            case 'unsupported':
              return {
                name: path,
                store: () => Promise.reject(new Error('only files and web links can be attached')),
              };
          }
        });
      case 'urls':
        return content.urls.map(url);
      case 'files':
        return content.files.map((file) =>
          bytes(fragmentName(file.name, file.type, prefix, now), async () => new Uint8Array(await file.arrayBuffer())),
        );
      case 'html':
        return [bytes(fragmentName(undefined, 'text/html', prefix, now), async () => new TextEncoder().encode(content.html))];
      case 'text':
        return [bytes(fragmentName(undefined, 'text/plain', prefix, now), async () => new TextEncoder().encode(content.text))];
      case 'none':
        return [];
    }
  }

  async function pastePathsOrText(view: EditorView, text: string, point: InsertionPoint) {
    let paths: string[] = [];
    try {
      paths = await options.readClipboardPaths();
    } catch (err) {
      console.warn('[editor-attachments] reading the clipboard failed:', err);
    }
    if (paths.length) {
      await storeAndInsertHere(pendingFromContent({ kind: 'paths', paths }, 'pasted'), point, 'input.paste');
      return;
    }
    // Only text after all: paste it where the default paste would have.
    if (disposed || options.getView() !== view) return;
    const range = rebaseRange(point.value, view.state.doc.toString(), point);
    const main = view.state.selection.main;
    insertIntoView(view, range?.start ?? main.from, range?.end ?? main.to, text, 'input.paste');
  }

  // ── Fragment drops and paste (domEventHandlers) ────────────────────────────

  const extension = EditorView.domEventHandlers({
    dragover(e, view) {
      if (internalDrag || !options.isActive() || !e.dataTransfer) return false;
      e.preventDefault();
      e.dataTransfer.dropEffect = 'copy';
      showIndicatorAt(e.clientX, e.clientY);
      return true;
    },
    dragleave(e) {
      const next = e.relatedTarget as Node | null;
      if (!next || !options.getContainer()?.contains(next)) hideIndicator();
      return false;
    },
    drop(e, view) {
      hideIndicator();
      const internal = internalDrag;
      // `dragend` does not fire when the source element went away mid-drag.
      internalDrag = false;
      if (internal || !options.isActive() || !e.dataTransfer) return false;
      const content = classifyDrop(e.dataTransfer);
      if (content.kind === 'none') return false;
      e.preventDefault();
      e.stopPropagation();
      const hit = viewHitTest(view, e.clientX, e.clientY);
      void storeAndInsertHere(pendingFromContent(content, 'dropped'), pointAt(view, hit?.offset), 'input.drop');
      return true;
    },
    paste(e, view) {
      if (!options.isActive() || !e.clipboardData) return false;
      const content = classifyPaste(e.clipboardData);
      if (content.kind === 'none') {
        const text = e.clipboardData.getData('text/plain');
        // Text-only clipboards keep the default paste, unless the text is the
        // path list a file manager puts beside copied files that the webview
        // did not expose: then Rust reads the files from the clipboard.
        if (!looksLikeCopiedPaths(text)) return false;
        e.preventDefault();
        e.stopPropagation();
        void pastePathsOrText(view, text, pointAt(view));
        return true;
      }
      e.preventDefault();
      e.stopPropagation();
      void storeAndInsertHere(pendingFromContent(content, 'pasted'), pointAt(view), 'input.paste');
      return true;
    },
  });

  // Anything dragged out of Cerbo's own window (a selection in the editor, a
  // link in a side panel) is dropped by the browser as before, not stored;
  // only drags from other windows and applications become Attachments.
  function onDragStart() {
    internalDrag = true;
  }

  function onDragEnd() {
    internalDrag = false;
    hideIndicator();
  }

  function start(): () => void {
    // ── OS file drops (Tauri native drag-drop: paths + position) ─────────────
    let unlistenNative: (() => void) | null = null;
    try {
      void getCurrentWebview()
        .onDragDropEvent((event) => {
          const payload = event.payload;
          if (payload.type === 'leave') {
            hideIndicator();
            return;
          }
          const view = options.getView();
          if (!view || !options.isActive()) return;
          const { x, y } = dropPositionToClient(payload.position, window.devicePixelRatio, navigator.userAgent);
          if (payload.type === 'enter' || payload.type === 'over') {
            if (isOverView(view, x, y)) showIndicatorAt(x, y);
            else hideIndicator();
            return;
          }
          // drop
          hideIndicator();
          if (!payload.paths.length || !isOverView(view, x, y)) return;
          const hit = viewHitTest(view, x, y);
          void storeAndInsertHere(pendingFromContent({ kind: 'paths', paths: payload.paths }, 'dropped'), pointAt(view, hit?.offset), 'input.drop');
        })
        .then((stop) => {
          if (disposed) stop();
          else unlistenNative = stop;
        })
        .catch((e) => console.warn('[editor-attachments] native drag-drop unavailable:', e));
    } catch (e) {
      // Outside Tauri (unit tests, plain browser) there is no webview to listen to.
      console.warn('[editor-attachments] native drag-drop unavailable:', e);
    }

    // Drag start and end are watched on the whole document to tell in-app drags.
    document.addEventListener('dragstart', onDragStart, true);
    document.addEventListener('dragend', onDragEnd, true);

    return () => {
      disposed = true;
      hideIndicator();
      unlistenNative?.();
      document.removeEventListener('dragstart', onDragStart, true);
      document.removeEventListener('dragend', onDragEnd, true);
    };
  }

  return { extension, start };
}
