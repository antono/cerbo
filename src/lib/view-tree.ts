/**
 * Views in the sidebar (spec `vault-views`, `desktop-view-switcher`; design
 * D8). A view is an alternative tree over the vault's objects. `buildViewTree`
 * turns what `view_get` returns into the `TreeNode`s the sidebar already
 * renders, and the functions below edit the stored nodes that `view_update`
 * takes back. Pure, so it is tested without a DOM or Tauri.
 */
import type { FolderNode, PageNode, TreeRow, TreeNode } from './page-tree';

export interface ViewMeta {
  uuid: string;
  title: string;
  /** Set on "All notes", the default view, which `view_list` returns first. */
  default?: boolean;
}

/**
 * The view to show for `id` (spec `vault-tree-view`): `null`, the default view,
 * for no id and for the default view's own uuid, which the list now carries;
 * the id itself for any other view. The sidebar shows the folder tree for null.
 */
export function viewIdToShow(id: string | null | undefined, views: readonly ViewMeta[]): string | null {
  if (!id) return null;
  const lower = id.toLowerCase();
  return views.some((v) => v.default && v.uuid.toLowerCase() === lower) ? null : id;
}

/** The views a page can be added to: every view but the default one and `except`. */
export function addableViews(views: readonly ViewMeta[], except: string | null): ViewMeta[] {
  return views.filter((v) => !v.default && v.uuid !== except);
}

/** The default view's entry, if the list has one. */
export function defaultView(views: readonly ViewMeta[]): ViewMeta | undefined {
  return views.find((v) => v.default);
}

/** A node as `view.toml` and `view_update` hold it. */
export type StoredNode =
  | { kind: 'folder'; name: string; children?: StoredNode[] }
  | { kind: 'object'; uuid: string }
  | { kind: 'query'; name: string; sparql: string };

/** A node as `view_get` returns it, objects looked up and queries run. */
export type ResolvedNode =
  | { kind: 'folder'; name: string; children: ResolvedNode[] }
  | { kind: 'page'; uuid: string; title: string; missing: boolean }
  /** An object without a page (an attachment, a database, a canvas). */
  | { kind: 'object'; uuid: string; title: string; objectType: string }
  | { kind: 'query'; name: string; children: ResolvedNode[]; total: number; error: string | null };

export interface ViewData {
  uuid: string;
  title: string;
  nodes: ResolvedNode[];
}

/** Where a view's own tree starts; a path never collides with a vault folder path. */
const ROOT = '~';

function countPages(nodes: TreeNode[]): number {
  return nodes.reduce((n, node) => n + (node.kind === 'page' ? 1 : node.pageCount), 0);
}

/**
 * The sidebar tree of a view. Folder paths are made up (`~0/1`, the indexes of
 * the stored node), so they are unique and never match a vault folder. A page
 * row's `key` is unique too: the same page may stand in several places. Nodes a
 * query produced are not stored, so their `nodePath` is null (not editable).
 */
export function buildViewTree(nodes: ResolvedNode[]): TreeNode[] {
  const walk = (level: ResolvedNode[], prefix: string, indexes: number[] | null, depth: number): TreeNode[] =>
    level.map((node, i): TreeNode => {
      const at = indexes ? [...indexes, i] : null;
      const path = prefix === ROOT ? `${ROOT}${i}` : `${prefix}/${indexes ? '' : 'q'}${i}`;
      if (node.kind === 'page') {
        const row: PageNode = {
          kind: 'page',
          path: null,
          uuid: node.uuid,
          title: node.missing ? 'Missing page' : node.title,
          depth,
          key: `v:${path}`,
          missing: node.missing,
          nodePath: at,
        };
        return row;
      }
      if (node.kind === 'object') {
        return {
          kind: 'page',
          path: null,
          uuid: node.uuid,
          title: node.title,
          depth,
          key: `v:${path}`,
          nodePath: at,
          objectType: node.objectType,
          noPage: true,
        };
      }
      const children = walk(node.children, path, node.kind === 'folder' ? at : null, depth + 1);
      const folder: FolderNode = {
        kind: 'folder',
        path,
        name: node.name,
        depth,
        pinned: false,
        pageCount: countPages(children),
        objectCount: countPages(children),
        children,
        nodePath: at,
      };
      if (node.kind === 'query') {
        folder.variant = 'query';
        folder.info = node.error
          ? `error: ${node.error}`
          : node.total > node.children.length
            ? `${node.children.length} of ${node.total}`
            : undefined;
      }
      return folder;
    });
  // Top-level paths are `~0`, `~1`; children extend the parent's path.
  return walk(nodes, ROOT, [], 0);
}

// ── Editing the stored nodes ─────────────────────────────────────────────────

/** The siblings that hold the node at `path`, and its index among them. */
function level(nodes: StoredNode[], path: number[]): { siblings: StoredNode[]; index: number } | null {
  let siblings = nodes;
  for (const i of path.slice(0, -1)) {
    const node = siblings[i];
    if (!node || node.kind !== 'folder') return null;
    siblings = node.children ?? [];
  }
  const index = path[path.length - 1];
  return index !== undefined && index >= 0 && index < siblings.length ? { siblings, index } : null;
}

/** A copy of `nodes` in which the level holding `path` is replaced by `edit`'s result. */
function editLevel(nodes: StoredNode[], path: number[], edit: (siblings: StoredNode[], index: number) => StoredNode[]): StoredNode[] {
  const rebuild = (siblings: StoredNode[], depth: number): StoredNode[] => {
    if (depth === path.length - 1) return edit(siblings, path[depth]);
    return siblings.map((node, i) =>
      i === path[depth] && node.kind === 'folder' ? { ...node, children: rebuild(node.children ?? [], depth + 1) } : node,
    );
  };
  return rebuild(nodes, 0);
}

/** `nodes` without the node at `path`. */
export function removeAt(nodes: StoredNode[], path: number[]): StoredNode[] {
  if (!level(nodes, path)) return nodes;
  return editLevel(nodes, path, (siblings, index) => siblings.filter((_, i) => i !== index));
}

/** Whether the node at `path` can move up (`-1`) or down (`+1`) among its siblings. */
export function canMoveAt(nodes: StoredNode[], path: number[], delta: -1 | 1): boolean {
  const at = level(nodes, path);
  if (!at) return false;
  const target = at.index + delta;
  return target >= 0 && target < at.siblings.length;
}

/** `nodes` with the node at `path` swapped with its neighbour; unchanged at either end. */
export function moveAt(nodes: StoredNode[], path: number[], delta: -1 | 1): StoredNode[] {
  if (!canMoveAt(nodes, path, delta)) return nodes;
  return editLevel(nodes, path, (siblings, index) => {
    const next = [...siblings];
    [next[index], next[index + delta]] = [next[index + delta], next[index]];
    return next;
  });
}

/** `nodes` with a reference to object `uuid` added at the end of the root. */
export function appendObject(nodes: StoredNode[], uuid: string): StoredNode[] {
  return [...nodes, { kind: 'object', uuid }];
}

/** The older name of {@link appendObject}. */
export const appendPage = appendObject;

/** Whether a reference to object `uuid` stands directly in the root of `nodes`. */
export function hasRootObject(nodes: StoredNode[], uuid: string): boolean {
  return nodes.some((n) => n.kind === 'object' && n.uuid === uuid);
}

/** The older name of {@link hasRootObject}. */
export const hasRootPage = hasRootObject;

/** Where a row is dropped in a view: same zones as the default tree. */
export type ViewDropZone = 'before' | 'after' | 'inside-first' | 'inside-last';

/** The drop zone of a view row at height `y`; query nodes take before/after only. */
export function viewDropZone(row: TreeRow, top: number, height: number, y: number): ViewDropZone {
  const rel = height > 0 ? (y - top) / height : 0.5;
  if (row.kind === 'page' || row.variant === 'query') return rel < 0.5 ? 'before' : 'after';
  if (rel < 0.25) return 'before';
  if (rel > 0.75) return row.expanded && row.hasChildren ? 'inside-first' : 'after';
  return 'inside-last';
}

/** The stored node at `path`, or null when the path names nothing. */
function nodeAt(nodes: StoredNode[], path: number[]): StoredNode | null {
  let siblings = nodes;
  let node: StoredNode | undefined;
  for (const i of path) {
    node = siblings[i];
    if (!node) return null;
    siblings = node.kind === 'folder' ? (node.children ?? []) : [];
  }
  return node ?? null;
}

/** A path after the node at `from` was removed: later siblings shift left. */
function adjustAfterRemoval(path: number[], from: number[]): number[] {
  // Only the sibling at `from`'s own level shifts; a removal inside a different
  // branch does not move the target's path.
  const levelOfSource = from.length - 1;
  if (levelOfSource >= path.length) return path;
  for (let i = 0; i < levelOfSource; i++) {
    if (from[i] !== path[i]) return path;
  }
  if (from[levelOfSource] < path[levelOfSource]) {
    const next = [...path];
    next[levelOfSource] = path[levelOfSource] - 1;
    return next;
  }
  return path;
}

/**
 * `nodes` after the stored node at `from` is dropped on the node at `target`
 * in `zone`. Returns null when the drop changes nothing, names nothing, or
 * would put a folder inside itself.
 */
export function dropViewNode(
  nodes: StoredNode[],
  from: number[],
  target: number[],
  zone: ViewDropZone,
): StoredNode[] | null {
  const source = nodeAt(nodes, from);
  const destination = nodeAt(nodes, target);
  if (!source || !destination) return null;
  if (from.length === target.length && from.every((v, i) => target[i] === v)) return null;
  if (source.kind === 'folder' && target.length >= from.length && from.every((v, i) => target[i] === v)) return null;
  if ((zone === 'inside-first' || zone === 'inside-last') && destination.kind !== 'folder') return null;

  const removed = removeAt(nodes, from);
  let parent: number[];
  let index: number;
  if (zone === 'inside-first' || zone === 'inside-last') {
    const folderPath = adjustAfterRemoval(target, from);
    const folder = nodeAt(removed, folderPath);
    if (!folder || folder.kind !== 'folder') return null;
    parent = folderPath;
    index = zone === 'inside-first' ? 0 : (folder.children ?? []).length;
  } else {
    const adjusted = adjustAfterRemoval(target, from);
    parent = adjusted.slice(0, -1);
    index = adjusted[adjusted.length - 1] + (zone === 'after' ? 1 : 0);
  }
  const sourceParent = from.slice(0, -1);
  const sourceIndex = from[from.length - 1];
  if (parent.length === sourceParent.length && parent.every((v, i) => v === sourceParent[i]) && index === sourceIndex) return null;
  return insertAt(removed, parent, index, source);
}

/** `nodes` with `node` inserted into `parent` at `index`. */
function insertAt(nodes: StoredNode[], parent: number[], index: number, node: StoredNode): StoredNode[] | null {
  if (parent.length === 0) {
    const next = [...nodes];
    next.splice(Math.max(0, Math.min(index, next.length)), 0, node);
    return next;
  }
  const parentNode = nodeAt(nodes, parent);
  if (!parentNode || parentNode.kind !== 'folder') return null;
  const insertInto = (siblings: StoredNode[], path: number[], depth: number): StoredNode[] =>
    siblings.map((n, i) => {
      if (i !== path[depth]) return n;
      if (depth === path.length - 1) {
        if (n.kind !== 'folder') return n;
        const children = [...(n.children ?? [])];
        children.splice(Math.max(0, Math.min(index, children.length)), 0, node);
        return { ...n, children };
      }
      if (n.kind !== 'folder') return n;
      return { ...n, children: insertInto(n.children ?? [], path, depth + 1) };
    });
  return insertInto(nodes, parent, 0);
}

/** `nodes` with the stored node at `from` moved to the end of the root. */
export function dropViewNodeAtRoot(nodes: StoredNode[], from: number[]): StoredNode[] | null {
  const source = nodeAt(nodes, from);
  if (!source) return null;
  if (from.length === 1 && from[0] === nodes.length - 1) return null;
  return [...removeAt(nodes, from), source];
}
