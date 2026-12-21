/**
 * A canvas as `canvas_read` returns it (core `CanvasObject`): JSON Canvas 1.0
 * (design D1) plus the object's uuid, title and `version`. Fields JSON Canvas
 * does not define are kept on each card and edge as they are.
 */

/** The kind of a card. */
export type CardType = 'text' | 'file' | 'link' | 'group';

/** A card. Coordinates and sizes are pixels. */
export interface CanvasCard {
  id: string;
  type: CardType;
  x: number;
  y: number;
  width: number;
  height: number;
  /** A preset `"1"`–`"6"` or a hex colour. */
  color?: string;
  /** Markdown of a `text` card. */
  text?: string;
  /** A `file` card's object, `cerbo:///<uuid>` (anything else is unresolved). */
  file?: string;
  subpath?: string;
  /** A `link` card's web page. */
  url?: string;
  /** A `group`'s label. */
  label?: string;
  background?: string;
  backgroundStyle?: string;
  /** Fields JSON Canvas 1.0 does not define. */
  [extra: string]: unknown;
}

/** A side of a card, where an edge starts or ends. */
export type Side = 'top' | 'right' | 'bottom' | 'left';

export const SIDES: readonly Side[] = ['top', 'right', 'bottom', 'left'];

/** A line between two cards. */
export interface CanvasEdge {
  id: string;
  fromNode: string;
  fromSide?: string;
  /** `none` (the default) or `arrow`. */
  fromEnd?: string;
  toNode: string;
  toSide?: string;
  /** `arrow` (the default) or `none`. */
  toEnd?: string;
  color?: string;
  label?: string;
  /** Fields JSON Canvas 1.0 does not define. */
  [extra: string]: unknown;
}

/** The board: cards in z-order (the first is at the back) and edges. */
export interface CanvasBoard {
  nodes: CanvasCard[];
  edges: CanvasEdge[];
}

export interface CanvasData extends CanvasBoard {
  uuid: string;
  title: string;
  /** Version of `canvas.json` as read; sent back as `baseVersion`. */
  version: string;
  /** Top-level fields other than `nodes` and `edges`. */
  [extra: string]: unknown;
}

/** One change to a canvas, as `canvas_edit` takes it (core `CanvasOp`). */
export type CanvasOp =
  | { kind: 'addNode'; node: CanvasCard }
  | { kind: 'updateNode'; id: string; fields: Record<string, unknown> }
  | { kind: 'removeNode'; id: string }
  | { kind: 'addEdge'; edge: CanvasEdge }
  | { kind: 'updateEdge'; id: string; fields: Record<string, unknown> }
  | { kind: 'removeEdge'; id: string };

/** What `canvas_edit` returns. */
export interface CanvasEditResult {
  canvas: CanvasData;
  /** Ids the `addNode`/`addEdge` operations added, in operation order. */
  added: string[];
}

/**
 * How the error refusing a stale `baseVersion` starts (core
 * `canvas::STALE_VERSION`): the editor then reloads the canvas.
 */
export const STALE_VERSION = 'the canvas changed since it was read';

/** Whether `error` (from `canvas_edit`) refused a stale `baseVersion`. */
export function isStale(error: unknown): boolean {
  return String(error).startsWith(STALE_VERSION);
}

/** A new card or edge id: 16 hex digits, like core's and Obsidian's. */
export function newId(): string {
  const bytes = new Uint8Array(8);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}
