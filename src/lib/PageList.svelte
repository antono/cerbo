<script lang="ts">
  /**
   * The sidebar page tree (spec `desktop-page-tree`, `sidebar-navigation`,
   * `desktop-tree-editing`). Rows are the visible flattening of the tree built
   * from `app.pages` and the vault layout, so keyboard focus is a plain index
   * step (design D5). Drag uses mouse events, not native DnD (D8, D7).
   */
  import {
    Folder,
    FolderOpen,
    ChevronRight,
    ChevronDown,
    Pencil,
    Trash2,
    FolderInput,
    FilePlus,
    FolderMinus,
    ArrowUp,
    ArrowDown,
    Search as QueryIcon,
    CircleX,
  } from 'lucide-svelte';
  import { tick, untrack } from 'svelte';
  import {
    app,
    openPage,
    triggerRename,
    triggerDelete,
    triggerMove,
    triggerRenameFolder,
    newPage,
    toggleFolder,
    collapseFolder,
    expandFolder,
    pageTree,
    placeRow,
    deleteFolder,
    inView,
    collapsedPaths,
    viewRemoveNode,
    viewMoveNode,
    addObjectToView,
    saveActiveViewNodes,
    setError,
    openCerboObject,
    saveTemporaryHere,
  } from './stores.svelte';
  import { rowIcon, rowTypeLabel, type RowObject } from './object-icons';
  import TemporarySection from './TemporarySection.svelte';
  import { objectRowMenu, type TreeMenuItem } from './tree-menu';
  import { AGENT_CONTEXT_AVAILABLE, agentContext } from './agent/context.svelte';
  import { kinds, kindsInTree } from './object-kinds/registry.js';
  import { newMenuItems } from './object-kinds/menu';
  import { isInputFocused } from './hotkeys';
  import { revealedAfterFocus } from './toolbar';
  import { insertionFor } from './link-picker';
  import {
    canMoveBy,
    flattenVisible,
    itemOf,
    moveBy,
    treeKeyAction,
    type Placement,
    type TreeItem,
    type TreeKey,
    type TreeRow,
  } from './page-tree';
  import { dropPlacement, dropZone, passedThreshold, rootPlacement, type DropZone } from './tree-drag';
  import { addableViews, canMoveAt, dropViewNode, dropViewNodeAtRoot, viewDropZone, type StoredNode } from './view-tree';
  import RowMenu, { type RowMenuItem } from './RowMenu.svelte';
  import ViewSwitcher from './ViewSwitcher.svelte';

  // Row buttons show on hover only; a touch screen has no hover, so it gets
  // none of them (three buttons and icons per row less to build). The row's
  // context menu offers the same actions.
  // A touch phone under WebKitGTK reports `hover: hover` (see app.css), so
  // the same narrow-touch fallback as the CSS rules counts as no hover.
  const canHover =
    typeof matchMedia === 'function' &&
    matchMedia('(hover: hover)').matches &&
    !matchMedia('(any-pointer: coarse) and (max-width: 768px)').matches;

  const tree = $derived(pageTree());
  const viewMode = $derived(inView());
  const rows = $derived(flattenVisible(tree, collapsedPaths()));

  let itemsList = $state<HTMLUListElement | null>(null);

  function rowKey(row: TreeRow): string {
    // A page may stand in several places of a view, each with its own key.
    return row.kind === 'folder' ? `f:${row.path}` : (row.key ?? `p:${row.uuid}`);
  }

  // ── Placing rows ─────────────────────────────────────────────────────────────

  async function place(p: Placement | null): Promise<boolean> {
    if (!p) return false;
    try {
      await placeRow(p);
      return true;
    } catch (err) {
      app.error = String(err);
      return false;
    }
  }

  function focusRow(key: string) {
    const li = itemsList?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`);
    li?.querySelector<HTMLButtonElement>('.row-btn')?.focus();
  }

  async function moveRow(row: TreeRow, delta: -1 | 1) {
    if (viewMode) {
      // In a view only the view's own order changes, never a page's folder.
      if (!row.nodePath) return;
      await viewMoveNode(row.nodePath, delta);
      await tick();
      focusRow(rowKey(row));
      return;
    }
    if (await place(moveBy(tree, row, delta))) {
      await tick();
      focusRow(rowKey(row));
    }
  }

  async function removeFolder(path: string) {
    try {
      await deleteFolder(path);
    } catch (err) {
      app.error = String(err);
    }
  }

  // ── Object rows (spec `object-tree`) ────────────────────────────────────────

  /** Whether the row's object is the one open in the editor or a viewer. */
  function isOpen(uuid: string): boolean {
    return uuid === (app.viewer?.uuid ?? app.currentUuid);
  }

  /** What the icon and type name are drawn from: the object as `object_list` gave it. */
  function rowObject(row: Extract<TreeRow, { kind: 'page' }>): RowObject {
    const entry = app.treeObjects?.find((o) => o.uuid === row.uuid);
    return { uuid: row.uuid, title: row.title, objectType: row.objectType, file: entry?.file ?? null };
  }

  /** Open a row as its `cerbo:` link opens: a page in the editor, any other object in its viewer. */
  function openRow(row: Extract<TreeRow, { kind: 'page' }>) {
    if (row.noPage) void openCerboObject(row.uuid);
    else void openPage(row.uuid);
  }

  // ── Context menu ─────────────────────────────────────────────────────────────

  let menu = $state<{ x: number; y: number; items: RowMenuItem[] } | null>(null);

  /** The view-local order and removal entries of a stored node. */
  function viewOrderItems(row: TreeRow): RowMenuItem[] {
    const path = row.nodePath ?? null;
    if (!path) return [];
    return [
      { label: 'Move up', icon: ArrowUp, disabled: !canMoveAt(app.viewNodes, path, -1), onSelect: () => void moveRow(row, -1) },
      { label: 'Move down', icon: ArrowDown, disabled: !canMoveAt(app.viewNodes, path, 1), onSelect: () => void moveRow(row, 1) },
      { label: 'Remove from view', icon: FolderMinus, danger: true, onSelect: () => void viewRemoveNode(path) },
    ];
  }

  function orderItems(row: TreeRow): RowMenuItem[] {
    return [
      { label: 'Move up', icon: ArrowUp, disabled: !canMoveBy(tree, row, -1), onSelect: () => void moveRow(row, -1) },
      { label: 'Move down', icon: ArrowDown, disabled: !canMoveBy(tree, row, 1), onSelect: () => void moveRow(row, 1) },
    ];
  }

  /** "Add to view" entries for an object, one per other view. */
  function addToViewItems(uuid: string): RowMenuItem[] {
    return addableViews(app.views, app.activeViewId)
      .map((v) => ({ label: `Add to view: ${v.title}`, icon: FilePlus, onSelect: () => void addObjectToView(v.uuid, uuid) }));
  }

  function copyRowLink(row: Extract<TreeRow, { kind: 'page' }>) {
    navigator.clipboard
      .writeText(insertionFor('link', { uuid: row.uuid, title: row.title }))
      .catch((e) => setError(`Copy link failed: ${e}`));
  }

  /** The full object row menu, shared by the default tree and a view. */
  function objectMenuItems(
    row: Extract<TreeRow, { kind: 'page' }>,
    order: TreeMenuItem[],
    addToView: TreeMenuItem[],
  ): TreeMenuItem[] {
    if (row.missing) return order;
    return objectRowMenu(
      row,
      {
        open: () => openRow(row),
        move: () => triggerMove(row.uuid),
        rename: () => triggerRename(row.uuid),
        remove: () => triggerDelete(row.uuid),
        copyLink: () => copyRowLink(row),
        addToChat: AGENT_CONTEXT_AVAILABLE ? () => addRowToChat(row) : undefined,
      },
      order,
      addToView,
    );
  }

  /** Add an object row to the agent composer's context (change `add-agent-chat-context`). */
  function addRowToChat(row: TreeRow) {
    if (row.kind === 'folder') return;
    agentContext.add({ path: row.uuid, title: row.title });
  }

  function menuItemsFor(row: TreeRow): RowMenuItem[] {
    if (viewMode) {
      if (row.kind === 'folder') return viewOrderItems(row);
      return objectMenuItems(row, viewOrderItems(row), row.missing ? [] : addToViewItems(row.uuid));
    }
    if (row.kind === 'folder') {
      const path = row.path;
      const items: RowMenuItem[] = [
        // The kinds that live in the tree (no view), created in this folder.
        ...newMenuItems(kindsInTree(), { path, labels: 'here', onError: setError }),
        { label: 'Rename folder', icon: Pencil, onSelect: () => triggerRenameFolder(path) },
        ...orderItems(row),
      ];
      // Hidden objects count too: deleting would strand them (spec `object-tree`).
      if (row.objectCount === 0) {
        items.push({ label: 'Delete folder', icon: FolderMinus, danger: true, onSelect: () => void removeFolder(path) });
      }
      return items;
    }
    return objectMenuItems(row, orderItems(row), addToViewItems(row.uuid));
  }

  // Every kind, at the root (spec `object-creation`, "New menu").
  const addItems: RowMenuItem[] = newMenuItems(kinds(), { labels: 'new', onError: setError });

  // A click that lands right after the context menu opened (some WebKit
  // builds report one for the right button) must not act on the row.
  // No menu yet: a click right after the tree mounts still counts.
  let menuOpenedAt = -Infinity;

  function openMenu(e: MouseEvent, row: TreeRow) {
    e.preventDefault();
    e.stopPropagation();
    menuOpenedAt = e.timeStamp;
    menu = { x: e.clientX, y: e.clientY, items: menuItemsFor(row) };
  }

  /** Right-click on sidebar space that is not a row: the Add menu. */
  function openAddMenu(e: MouseEvent) {
    // New pages and folders belong to the vault's own tree, not to a view.
    if (viewMode || (e.target as Element | null)?.closest('.item')) return;
    e.preventDefault();
    menuOpenedAt = e.timeStamp;
    menu = { x: e.clientX, y: e.clientY, items: addItems };
  }

  function isRowClick(e: MouseEvent): boolean {
    return e.button === 0 && e.timeStamp - menuOpenedAt > 400 && !suppressClick;
  }

  // ── Keyboard ─────────────────────────────────────────────────────────────────

  function rowButtons(): HTMLButtonElement[] {
    return Array.from(itemsList?.querySelectorAll<HTMLButtonElement>('.row-btn') ?? []);
  }

  function focusedIndex(): number {
    return rowButtons().indexOf(document.activeElement as HTMLButtonElement);
  }

  const treeKeys: Record<string, TreeKey> = {
    j: 'next',
    J: 'next',
    ArrowDown: 'next',
    k: 'prev',
    K: 'prev',
    ArrowUp: 'prev',
    h: 'left',
    ArrowLeft: 'left',
    l: 'right',
    ArrowRight: 'right',
    Enter: 'enter',
    ' ': 'space',
  };

  const moveKeys: Record<string, -1 | 1> = { ArrowUp: -1, k: -1, K: -1, ArrowDown: 1, j: 1, J: 1 };

  function handleListKeydown(e: KeyboardEvent) {
    if (isInputFocused()) return;

    // Alt+ArrowUp/Down and Alt+k/j move the focused row among its siblings.
    if (e.altKey && !e.ctrlKey && !e.metaKey && e.key in moveKeys) {
      const row = rows[focusedIndex()];
      if (!row) return;
      e.preventDefault();
      e.stopPropagation();
      void moveRow(row, moveKeys[e.key]);
      return;
    }
    if (e.altKey || e.ctrlKey || e.metaKey) return;

    const index = focusedIndex();
    const row = rows[index];

    // This handler only runs while focus is inside the tree, so the tree owns
    // its keys in both editor modes. Every key it handles stops here: the
    // layout's window listener would otherwise also scroll the preview (j/k,
    // arrows) or act on the open page (r, m, Delete).
    if (e.key === 'r') {
      e.preventDefault();
      e.stopPropagation();
      if (row?.kind === 'folder') {
        if (!viewMode) triggerRenameFolder(row.path);
      }
      else {
        const uuid = row?.kind === 'page' ? row.uuid : app.currentUuid;
        if (uuid) triggerRename(uuid);
      }
      return;
    }
    if (e.key === 'm') {
      e.preventDefault();
      e.stopPropagation();
      if (row?.kind === 'folder') {
        if (!viewMode) triggerRenameFolder(row.path);
      }
      else {
        const uuid = row?.kind === 'page' ? row.uuid : app.currentUuid;
        if (uuid) triggerMove(uuid);
      }
      return;
    }
    if (e.key === 'Delete' || e.key === 'Backspace') {
      // In a view the key takes the row out of the view; it never deletes a page.
      if (viewMode) {
        e.preventDefault();
        e.stopPropagation();
        if (row?.nodePath) void viewRemoveNode(row.nodePath);
        return;
      }
      if (row?.kind === 'folder') return;
      e.preventDefault();
      e.stopPropagation();
      const uuid = row?.kind === 'page' ? row.uuid : app.currentUuid;
      if (uuid) triggerDelete(uuid);
      return;
    }

    const key: TreeKey | undefined = e.key === 'Tab' ? (e.shiftKey ? 'prev' : 'next') : treeKeys[e.key];
    if (!key) return;
    // A tree key is consumed even when it has nothing to do (h on a root
    // page, k on the first row), so it never falls through to the preview.
    e.preventDefault();
    e.stopPropagation();
    const action = treeKeyAction(rows, index, key);
    if (!action) return;
    switch (action.kind) {
      case 'focus':
        rowButtons()[action.index]?.focus();
        break;
      case 'collapse':
        collapseFolder(action.path);
        break;
      case 'expand':
        expandFolder(action.path);
        break;
      case 'toggle':
        toggleFolder(action.path);
        break;
      case 'open': {
        const row = rows.find((r): r is Extract<TreeRow, { kind: 'page' }> => r.kind === 'page' && r.uuid === action.uuid);
        if (row) openRow(row);
        else void openPage(action.uuid);
        break;
      }
    }
  }

  // Keep the active page's row in view when the open page changes (after a
  // search, a link, a restore). Not on collapse/expand: that would pull the
  // list away from the focused row.
  $effect(() => {
    const uuid = app.currentUuid;
    if (!uuid) return;
    void tick().then(() => {
      const el = itemsList?.querySelector(`[data-uuid="${CSS.escape(uuid)}"]`);
      el?.scrollIntoView({ block: 'nearest' });
    });
  });

  // ── Pointer drag (add-virtual-path-tree D8, add-sidebar-ordering D7) ─────────
  // Mouse events, not pointer events: WebKit turns a left press into a chorded
  // `pointermove` (no `pointerdown`) while it still counts another button as
  // held, which happens when a context menu swallowed a right-button release.
  // `mousedown` fires for every press.

  interface Drag {
    item: TreeItem | null;
    /** The stored node of a view row being moved. */
    nodePath: number[] | null;
    key: string;
    label: string;
    x: number;
    y: number;
    /** The row under the pointer and its zone, or 'root' for the root zone. */
    target: { key: string; zone: DropZone } | 'root' | null;
    placement: Placement | null;
  }

  let pending: { row: TreeRow; x: number; y: number } | null = null;
  let drag = $state<Drag | null>(null);
  // The click that ends a drag must not open or toggle the row.
  let suppressClick = false;

  function onRowMouseDown(e: MouseEvent, row: TreeRow) {
    if (e.button !== 0 || (e.target as Element | null)?.closest('.page-actions')) return;
    // A query child is computed, not stored: nothing to move in the view.
    if (viewMode && !row.nodePath) return;
    pending = { row, x: e.clientX, y: e.clientY };
    window.addEventListener('mousemove', onPointerMove, true);
    window.addEventListener('mouseup', onPointerUp, true);
    window.addEventListener('keydown', onDragKeydown, true);
    window.addEventListener('blur', endDrag);
  }

  function hoverTarget(x: number, y: number, d: Drag): Pick<Drag, 'target' | 'placement'> {
    const el = document.elementFromPoint(x, y);
    const li = el?.closest<HTMLElement>('.page-list .item[data-key]');
    if (li) {
      const target = rows.find((r) => rowKey(r) === li.dataset.key);
      if (!target) return { target: null, placement: null };
      const rect = li.getBoundingClientRect();
      if (viewMode) {
        if (!target.nodePath || !d.nodePath) return { target: null, placement: null };
        const zone = viewDropZone(target, rect.top, rect.height, y);
        const next = dropViewNode(app.viewNodes, d.nodePath, target.nodePath, zone);
        return next
          ? { target: { key: rowKey(target), zone }, placement: null }
          : { target: null, placement: null };
      }
      if (!d.item) return { target: null, placement: null };
      const zone = dropZone(target, rect.top, rect.height, y);
      const placement = dropPlacement(tree, d.item, target, zone);
      return placement ? { target: { key: rowKey(target), zone }, placement } : { target: null, placement: null };
    }
    if (el?.closest('.page-list .root-drop')) {
      if (viewMode) {
        const next = d.nodePath ? dropViewNodeAtRoot(app.viewNodes, d.nodePath) : null;
        return next ? { target: 'root', placement: null } : { target: null, placement: null };
      }
      if (!d.item) return { target: null, placement: null };
      const placement = rootPlacement(tree, d.item);
      return placement ? { target: 'root', placement } : { target: null, placement: null };
    }
    return { target: null, placement: null };
  }

  function onPointerMove(e: MouseEvent) {
    if (!drag) {
      if (!pending || !passedThreshold(e.clientX - pending.x, e.clientY - pending.y)) return;
      const row = pending.row;
      drag = {
        item: viewMode ? null : itemOf(row),
        nodePath: viewMode ? (row.nodePath ?? null) : null,
        key: rowKey(row),
        label: row.kind === 'folder' ? row.name : row.title,
        x: e.clientX,
        y: e.clientY,
        target: null,
        placement: null,
      };
      document.body.classList.add('tree-dragging');
    }
    e.preventDefault();
    drag.x = e.clientX;
    drag.y = e.clientY;
    Object.assign(drag, hoverTarget(e.clientX, e.clientY, drag));
  }

  function onPointerUp() {
    const finished = drag;
    endDrag();
    if (!finished) return;
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    if (finished.nodePath) {
      const target = finished.target;
      let next: StoredNode[] | null = null;
      if (target === 'root') next = dropViewNodeAtRoot(app.viewNodes, finished.nodePath);
      else if (target) {
        const row = rows.find((r) => rowKey(r) === target.key);
        if (row?.nodePath) next = dropViewNode(app.viewNodes, finished.nodePath, row.nodePath, target.zone);
      }
      if (next) void saveActiveViewNodes(next);
      return;
    }
    void place(finished.placement);
  }

  function onDragKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !drag) return;
    e.preventDefault();
    e.stopPropagation();
    endDrag();
  }

  function endDrag() {
    pending = null;
    drag = null;
    document.body.classList.remove('tree-dragging');
    window.removeEventListener('mousemove', onPointerMove, true);
    window.removeEventListener('mouseup', onPointerUp, true);
    window.removeEventListener('keydown', onDragKeydown, true);
    window.removeEventListener('blur', endDrag);
  }

  function dropClass(row: TreeRow): string {
    const t = drag?.target;
    if (!t || t === 'root' || t.key !== rowKey(row)) return '';
    return t.zone === 'before' ? 'drop-before' : t.zone === 'after' ? 'drop-after' : 'drop-inside';
  }

  // ── Folder revealed from the toolbar path ───────────────────────────────────

  // A toolbar path segment selects its folder (spec `desktop-window-toolbar`):
  // the store expands the parents, the tree focuses and scrolls to the row.
  $effect(() => {
    const path = app.revealedFolder;
    if (path === null) return;
    void tick().then(() => {
      const key = `f:${path}`;
      const li = itemsList?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`);
      li?.scrollIntoView({ block: 'nearest' });
      focusRow(key);
    });
  });

  // Focus moving to another row (j/k, a click) moves the selection with it,
  // so the revealed folder does not stay highlighted next to the page row.
  function onTreeFocusIn(e: FocusEvent) {
    const key = (e.target as HTMLElement | null)?.closest<HTMLElement>('[data-key]')?.dataset.key ?? null;
    const next = revealedAfterFocus(app.revealedFolder, key);
    if (next !== app.revealedFolder) app.revealedFolder = next;
  }

  // Opening another page moves the selection back to its row. Not on mount:
  // a reveal shows the tree and must keep its folder selected.
  let selectedUuid = untrack(() => app.currentUuid);
  $effect(() => {
    const uuid = app.currentUuid;
    if (uuid === selectedUuid) return;
    selectedUuid = uuid;
    app.revealedFolder = null;
  });
</script>

<aside class="page-list">
  <ViewSwitcher />
  <!-- Temporary objects are not in the tree (spec `temporary-objects`). -->
  <TemporarySection
    objects={app.temporary}
    activeUuid={app.viewer?.uuid ?? app.currentUuid}
    onOpen={(uuid) => void openCerboObject(uuid)}
    onSave={(uuid) => void saveTemporaryHere(uuid)}
    onDiscard={(uuid) => (app.confirmDiscardTemporary = uuid)}
  />
  <!-- Tree rows -->
  <div
    class="items-wrap"
    onkeydown={handleListKeydown}
    onfocusin={onTreeFocusIn}
    oncontextmenu={openAddMenu}
    role="tree"
    tabindex="0"
    aria-label="Page tree"
  >
    <ul class="items" bind:this={itemsList}>
      {#each rows as row (rowKey(row))}
        {#if row.kind === 'folder'}
          <li
            class="item folder {dropClass(row)}"
            class:dragging={drag?.key === rowKey(row)}
            style="--indent: {0.5 + row.depth * 0.875}rem"
            role="treeitem"
            aria-selected={app.revealedFolder === row.path}
            class:revealed={app.revealedFolder === row.path}
            aria-expanded={row.expanded}
            aria-level={row.depth + 1}
            data-kind="folder"
            data-key={rowKey(row)}
            data-path={row.path}
            onmousedown={(e) => onRowMouseDown(e, row)}
            oncontextmenu={(e) => openMenu(e, row)}
          >
            <button
              class="row-btn"
              style="padding-left: var(--indent)"
              onclick={(e) => { if (isRowClick(e)) toggleFolder(row.path); }}
              title={row.path}
            >
              <span class="chevron">
                {#if row.expanded}<ChevronDown size={12} />{:else}<ChevronRight size={12} />{/if}
              </span>
              {#if row.variant === 'query'}<QueryIcon size={14} class="opacity-70" />{:else if row.expanded}<FolderOpen size={14} class="opacity-70" />{:else}<Folder size={14} class="opacity-70" />{/if}
              <span class="label">{row.name}</span>
              {#if row.info}<span class="info" class:error={row.info.startsWith('error')}>{row.info}</span>{/if}
            </button>
            {#if canHover && !viewMode}
            <div class="page-actions">
              <button
                class="icon-btn small"
                title="New note here"
                onclick={(e) => { e.stopPropagation(); void newPage(row.path); }}
              >
                <FilePlus size={12} />
              </button>
              <button
                class="icon-btn small"
                title="Rename folder"
                onclick={(e) => { e.stopPropagation(); triggerRenameFolder(row.path); }}
              >
                <Pencil size={12} />
              </button>
            </div>
            {/if}
          </li>
        {:else}
          <li
            class="item page {dropClass(row)}"
            class:active={isOpen(row.uuid)}
            class:dragging={drag?.key === rowKey(row)}
            class:missing={row.missing}
            style="--indent: {0.75 + row.depth * 0.875}rem"
            role="treeitem"
            aria-selected={isOpen(row.uuid)}
            aria-level={row.depth + 1}
            data-kind="page"
            data-object-type={row.objectType ?? 'Note'}
            data-key={rowKey(row)}
            data-uuid={row.uuid}
            data-path={row.path ?? ''}
            onmousedown={(e) => onRowMouseDown(e, row)}
            oncontextmenu={(e) => openMenu(e, row)}
          >
            <button
              class="row-btn page-btn"
              style="padding-left: var(--indent)"
              onclick={(e) => { if (isRowClick(e) && !row.missing) openRow(row); }}
            >
              {#if row.missing}<CircleX size={14} class="opacity-70" />{:else}{@const Icon = rowIcon(rowObject(row))}<Icon size={14} class="opacity-70" />{/if}
              <span class="label">{row.title}</span>
              {#if row.objectType}<span class="sr-only">, {rowTypeLabel(rowObject(row))}</span>{/if}
            </button>
            {#if canHover && !viewMode}
            <div class="page-actions">
              <button
                class="icon-btn small"
                title="Move to…"
                onclick={(e) => { e.stopPropagation(); triggerMove(row.uuid); }}
              >
                <FolderInput size={12} />
              </button>
              <button
                class="icon-btn small"
                title="Rename"
                onclick={(e) => { e.stopPropagation(); triggerRename(row.uuid); }}
              >
                <Pencil size={12} />
              </button>
              <button
                class="icon-btn small danger"
                title="Delete"
                onclick={(e) => { e.stopPropagation(); triggerDelete(row.uuid); }}
              >
                <Trash2 size={12} />
              </button>
            </div>
            {/if}
          </li>
        {/if}
      {/each}
      {#if rows.length === 0 && !app.loading}
        <li class="empty-hint">No pages yet.</li>
      {/if}
    </ul>
    <!-- The space below the rows: dropping here puts the row last at the
         root; right-clicking it opens the Add menu. -->
    <div class="root-drop" class:visible={drag !== null} class:drop-target={drag?.target === 'root'} role="presentation">
      {#if drag}<span>{viewMode ? 'Drop here to move to the end' : 'Drop here to move to the root'}</span>{/if}
    </div>
  </div>
</aside>

{#if drag}
  <div class="drag-ghost" style="left: {drag.x + 12}px; top: {drag.y + 8}px">{drag.label}</div>
{/if}

{#if menu}
  <RowMenu x={menu.x} y={menu.y} items={menu.items} onClose={() => (menu = null)} />
{/if}

<style>
  .page-list {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
    font-size: 0.875rem;
  }
  .icon-btn {
    display: flex; align-items: center; justify-content: center;
    width: 1.5rem; height: 1.5rem;
    border: none; background: transparent; cursor: pointer; border-radius: 0.25rem;
    font-size: 1rem; color: var(--muted-foreground);
  }
  .icon-btn:hover { background: var(--accent-hover); color: var(--fg); }
  .icon-btn.small { width: 1.25rem; height: 1.25rem; font-size: 0.75rem; opacity: 0; }
  .icon-btn.danger:hover { color: #dc2626; background: #fee2e2; }

  .items-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    outline: none;
    user-select: none;
    -webkit-user-select: none;
  }
  .items {
    list-style: none;
    padding: 0.25rem;
    margin: 0;
  }
  .item {
    position: relative;
    display: flex; align-items: center; gap: 0.25rem;
    border-radius: 0.375rem;
    padding: 0;
    margin-bottom: 0.0625rem;
  }
  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .row-btn { padding-top: 0.75rem; padding-bottom: 0.75rem; }
    /* Rows off screen are not laid out or painted: a long vault opens fast.
       Touch only: paint containment would clip the mouse drop lines. */
    .item { content-visibility: auto; contain-intrinsic-size: auto 2.75rem; }
  }
  .item:hover .icon-btn.small { opacity: 1; }
  .item.active,
  .item.revealed { background: var(--accent); }
  .item.dragging { opacity: 0.5; }
  .item.drop-inside { background: var(--accent-hover); box-shadow: inset 0 0 0 1px var(--primary); }
  .item.drop-before::before,
  .item.drop-after::after {
    content: '';
    position: absolute;
    left: var(--indent);
    right: 0.25rem;
    height: 2px;
    border-radius: 1px;
    background: var(--primary);
    pointer-events: none;
  }
  .item.drop-before::before { top: -1.5px; }
  .item.drop-after::after { bottom: -1.5px; }
  .row-btn {
    flex: 1; text-align: left; padding: 0.4375rem 0.75rem;
    display: flex; align-items: center; gap: 0.5rem;
    border: none; background: transparent; cursor: pointer;
    border-radius: 0.375rem; font-size: 0.875rem; color: inherit;
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    min-width: 0;
    outline: none;
  }
  .row-btn:focus-visible { box-shadow: inset 0 0 0 1px var(--primary); }
  .row-btn .label { overflow: hidden; text-overflow: ellipsis; }
  .folder .row-btn { color: var(--muted-foreground); font-weight: 500; }
  .folder .row-btn:hover { color: var(--fg); }
  .chevron { display: flex; align-items: center; width: 0.75rem; flex-shrink: 0; }
  .page-actions { display: flex; gap: 0.125rem; padding-right: 0.25rem; flex-shrink: 0; }
  .item.missing .label { opacity: 0.55; font-style: italic; }
  .info { margin-left: auto; padding-left: 0.5rem; font-size: 0.7rem; font-weight: 400; color: var(--muted-foreground); flex-shrink: 0; }
  .info.error { color: #dc2626; }
  .empty-hint { padding: 0.75rem; color: var(--muted-foreground); font-size: 0.8125rem; }

  .root-drop {
    flex: 1;
    min-height: 1.5rem;
    margin: 0.25rem;
    border-radius: 0.375rem;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 0.75rem;
    color: var(--muted-foreground);
    border: 1px dashed transparent;
  }
  .root-drop.visible { border-color: var(--border); }
  .root-drop.drop-target { border-color: var(--primary); background: var(--accent-hover); }

  .drag-ghost {
    position: fixed;
    z-index: 950;
    pointer-events: none;
    padding: 0.2rem 0.5rem;
    border-radius: 0.375rem;
    background: var(--bg);
    border: 1px solid var(--border);
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.15);
    font-size: 0.8125rem;
    white-space: nowrap;
  }
  :global(body.tree-dragging),
  :global(body.tree-dragging *) {
    cursor: grabbing !important;
  }
</style>
