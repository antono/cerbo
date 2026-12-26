/**
 * JSON Canvas ↔ Svelte Flow (design D6): the canvas viewer shows a board as
 * Svelte Flow nodes and edges and saves it back as `canvas_edit` operations.
 * Pure, so both directions are unit-tested.
 *
 * - A card becomes a node of the card's type (`text`, `file`, `link`,
 *   `group`). Its stored fields stay in `data.card`; only the position and
 *   size live on the node. Editing a card's content means changing
 *   `data.card`.
 * - JSON Canvas has no parent field. A card inside a group's box (the
 *   smallest such group) gets it as `parentId`, so dragging the group drags
 *   it; its position is then relative to the group. Parents are only in the
 *   view: only absolute positions are saved, so a wrong guess never changes
 *   data. {@link reparent} recomputes them after a drag.
 * - An edge's sides are the handles it uses (`sourceHandle` = `fromSide`,
 *   `targetHandle` = `toSide`); its stored fields stay in `data.edge`.
 * - {@link boardOps} diffs the nodes and edges against the board last read
 *   and gives the operations that turn one into the other; none when nothing
 *   changed.
 */

import type { Edge, Node } from '@xyflow/svelte';
import { SIDES, type CanvasBoard, type CanvasCard, type CanvasEdge, type CanvasOp, type CardType } from './canvas';

export interface CardData extends Record<string, unknown> {
  /** The card as stored; `x`, `y`, `width`, `height` as last read. */
  card: CanvasCard;
}

export interface LinkData extends Record<string, unknown> {
  /** The edge as stored; `fromNode`, `toNode` and sides as last read. */
  edge: CanvasEdge;
}

export type FlowNode = Node<CardData, CardType>;
export type FlowEdge = Edge<LinkData>;

/** Svelte Flow's closed arrow marker, for an edge end that is an `arrow`. */
const ARROW = 'arrowclosed';

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

const area = (b: Box) => b.width * b.height;

/** Whether `inner` lies wholly inside `outer` (edges may touch). */
function contains(outer: Box, inner: Box): boolean {
  return (
    inner.x >= outer.x &&
    inner.y >= outer.y &&
    inner.x + inner.width <= outer.x + outer.width &&
    inner.y + inner.height <= outer.y + outer.height
  );
}

/**
 * The group each card lies in: the smallest group whose box holds the card's
 * box. A group's parent must be strictly larger, so groups never contain
 * each other in a circle.
 */
export function groupParents(cards: readonly CanvasCard[]): Map<string, string> {
  const groups = cards.filter((c) => c.type === 'group');
  const parents = new Map<string, string>();
  for (const card of cards) {
    let best: CanvasCard | null = null;
    for (const g of groups) {
      if (g.id === card.id || !contains(g, card)) continue;
      if (card.type === 'group' && area(g) <= area(card)) continue;
      if (!best || area(g) < area(best)) best = g;
    }
    if (best) parents.set(card.id, best.id);
  }
  return parents;
}

/**
 * Cards in the order Svelte Flow needs (a parent before its children):
 * groups from the largest down, then the other cards in z-order.
 */
function flowOrder<T>(items: readonly T[], card: (item: T) => CanvasCard): T[] {
  const groups = items.filter((i) => card(i).type === 'group');
  groups.sort((a, b) => area(card(b)) - area(card(a)));
  return [...groups, ...items.filter((i) => card(i).type !== 'group')];
}

/** The Svelte Flow node of `card`, positioned relative to `parent`. */
function cardNode(card: CanvasCard, parent: CanvasCard | undefined): FlowNode {
  const node: FlowNode = {
    id: card.id,
    type: card.type,
    position: { x: card.x - (parent?.x ?? 0), y: card.y - (parent?.y ?? 0) },
    width: card.width,
    height: card.height,
    data: { card: { ...card } },
  };
  if (parent) node.parentId = parent.id;
  return node;
}

const side = (value: unknown): string | undefined =>
  typeof value === 'string' && (SIDES as readonly string[]).includes(value) ? value : undefined;

/** The Svelte Flow edge of `edge`. */
export function edgeToFlow(edge: CanvasEdge): FlowEdge {
  const flow: FlowEdge = {
    id: edge.id,
    type: 'canvas',
    source: edge.fromNode,
    target: edge.toNode,
    data: { edge: { ...edge } },
  };
  const from = side(edge.fromSide);
  const to = side(edge.toSide);
  if (from) flow.sourceHandle = from;
  if (to) flow.targetHandle = to;
  if (edge.toEnd !== 'none') flow.markerEnd = ARROW;
  if (edge.fromEnd === 'arrow') flow.markerStart = ARROW;
  if (typeof edge.label === 'string') flow.label = edge.label;
  return flow;
}

/** The board as Svelte Flow nodes (parents first) and edges. */
export function canvasToFlow(board: CanvasBoard): { nodes: FlowNode[]; edges: FlowEdge[] } {
  const byId = new Map(board.nodes.map((c) => [c.id, c]));
  const parents = groupParents(board.nodes);
  const nodes = flowOrder(board.nodes, (c) => c).map((c) => {
    const parent = parents.get(c.id);
    return cardNode(c, parent ? byId.get(parent) : undefined);
  });
  return { nodes, edges: board.edges.map(edgeToFlow) };
}

/** Each node's position on the board, its parents' positions added. */
export function absolutePositions(nodes: readonly FlowNode[]): Map<string, { x: number; y: number }> {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const out = new Map<string, { x: number; y: number }>();
  const visit = (node: FlowNode, seen: Set<string>): { x: number; y: number } => {
    const known = out.get(node.id);
    if (known) return known;
    let { x, y } = node.position;
    const parent = node.parentId ? byId.get(node.parentId) : undefined;
    if (parent && !seen.has(parent.id)) {
      seen.add(node.id);
      const p = visit(parent, seen);
      x += p.x;
      y += p.y;
    }
    const pos = { x, y };
    out.set(node.id, pos);
    return pos;
  };
  for (const n of nodes) visit(n, new Set());
  return out;
}

/**
 * A coordinate from the view for a field stored as `stored`: the stored
 * value when the view did not move it (sums of relative positions may be off
 * by a rounding error), else whole pixels.
 */
function coordinate(value: number, stored: number | undefined): number {
  if (typeof stored === 'number' && Math.abs(value - stored) < 1e-6) return stored;
  return Math.round(value);
}

/** The node's size: set by a resize, else as measured, else as stored. */
function size(node: FlowNode): { width: number; height: number } {
  const card = node.data.card;
  return {
    width: node.width ?? node.measured?.width ?? card.width,
    height: node.height ?? node.measured?.height ?? card.height,
  };
}

/** The card `node` stands for, at absolute position `pos`. */
function nodeCard(node: FlowNode, pos: { x: number; y: number }): CanvasCard {
  const card = node.data.card;
  const { width, height } = size(node);
  return {
    ...card,
    id: node.id,
    x: coordinate(pos.x, card.x),
    y: coordinate(pos.y, card.y),
    width: coordinate(width, card.width),
    height: coordinate(height, card.height),
  };
}

/** The edge `flow` stands for. */
export function flowToEdge(flow: FlowEdge): CanvasEdge {
  const stored = flow.data?.edge;
  const edge: CanvasEdge = { ...stored, id: flow.id, fromNode: flow.source, toNode: flow.target };
  const from = side(flow.sourceHandle) ?? (flow.source === stored?.fromNode ? stored?.fromSide : undefined);
  const to = side(flow.targetHandle) ?? (flow.target === stored?.toNode ? stored?.toSide : undefined);
  if (from === undefined) delete edge.fromSide;
  else edge.fromSide = from;
  if (to === undefined) delete edge.toSide;
  else edge.toSide = to;
  return edge;
}

/** The cards of `nodes`, at their absolute positions, in `nodes`' order. */
export function flowCards(nodes: readonly FlowNode[]): CanvasCard[] {
  const abs = absolutePositions(nodes);
  return nodes.map((n) => nodeCard(n, abs.get(n.id) ?? n.position));
}

/**
 * The board the view shows: cards and edges still on `base` keep their
 * z-order, new ones follow in view order (as `addNode` puts them on top).
 */
export function flowToCanvas(base: CanvasBoard, nodes: readonly FlowNode[], edges: readonly FlowEdge[]): CanvasBoard {
  const cards = new Map(flowCards(nodes).map((c) => [c.id, c]));
  const links = new Map(edges.map((e) => [e.id, flowToEdge(e)]));
  const inOrder = <T extends { id: string }>(stored: readonly { id: string }[], now: Map<string, T>): T[] => {
    const kept = stored.flatMap((s) => (now.has(s.id) ? [now.get(s.id)!] : []));
    const storedIds = new Set(stored.map((s) => s.id));
    return [...kept, ...[...now.values()].filter((v) => !storedIds.has(v.id))];
  };
  return { nodes: inOrder(base.nodes, cards), edges: inOrder(base.edges, links) };
}

function equal(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a as object).filter((k) => (a as Record<string, unknown>)[k] !== undefined);
  const kb = Object.keys(b as object).filter((k) => (b as Record<string, unknown>)[k] !== undefined);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => equal((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}

/**
 * The fields of `now` that differ from `before`, for an `update…` operation:
 * a changed or new field with its value, a removed one as `null`. `fixed`
 * fields (ids, type) are never sent.
 */
function changedFields(
  before: Record<string, unknown>,
  now: Record<string, unknown>,
  fixed: ReadonlySet<string>,
): Record<string, unknown> | null {
  const fields: Record<string, unknown> = {};
  for (const key of new Set([...Object.keys(before), ...Object.keys(now)])) {
    if (fixed.has(key)) continue;
    const a = before[key];
    const b = now[key];
    if (equal(a, b)) continue;
    fields[key] = b === undefined ? null : b;
  }
  return Object.keys(fields).length ? fields : null;
}

const FIXED_CARD = new Set(['id', 'type']);
const FIXED_EDGE = new Set(['id']);

/**
 * The operations that turn `base` (the board last read) into the board the
 * view shows: removed edges, removed cards (their edges go with them), new
 * cards, changed cards, new edges, changed edges, in that order so that
 * every step leaves a valid board. No change, no operations.
 */
export function boardOps(base: CanvasBoard, nodes: readonly FlowNode[], edges: readonly FlowEdge[]): CanvasOp[] {
  const ops: CanvasOp[] = [];
  const cards = flowCards(nodes);
  const cardIds = new Set(cards.map((c) => c.id));
  const baseCards = new Map(base.nodes.map((c) => [c.id, c]));
  const removedCards = base.nodes.filter((c) => !cardIds.has(c.id)).map((c) => c.id);
  const gone = new Set(removedCards);

  const links = edges.map(flowToEdge);
  const linkIds = new Set(links.map((e) => e.id));
  const baseLinks = new Map(base.edges.map((e) => [e.id, e]));

  for (const e of base.edges) {
    if (linkIds.has(e.id) || gone.has(e.fromNode) || gone.has(e.toNode)) continue;
    ops.push({ kind: 'removeEdge', id: e.id });
  }
  for (const id of removedCards) ops.push({ kind: 'removeNode', id });
  // New cards in z-order: the view lists groups first, the board keeps order.
  for (const c of cards) if (!baseCards.has(c.id)) ops.push({ kind: 'addNode', node: c });
  for (const c of cards) {
    const before = baseCards.get(c.id);
    if (!before) continue;
    const fields = changedFields(before, c, FIXED_CARD);
    if (fields) ops.push({ kind: 'updateNode', id: c.id, fields });
  }
  for (const e of links) if (!baseLinks.has(e.id)) ops.push({ kind: 'addEdge', edge: e });
  for (const e of links) {
    const before = baseLinks.get(e.id);
    if (!before) continue;
    const fields = changedFields(before, e, FIXED_EDGE);
    if (fields) ops.push({ kind: 'updateEdge', id: e.id, fields });
  }
  return ops;
}

/** The board's zoom limits, shared by Svelte Flow and its pinch/Ctrl+wheel zoom. */
export const BOARD_MIN_ZOOM = 0.05;
export const BOARD_MAX_ZOOM = 4;

/** Svelte Flow's viewport on the board: offset and zoom. */
export interface BoardViewport {
  x: number;
  y: number;
  zoom: number;
}

/**
 * The zoom factor of a pinch or Ctrl+wheel event, as Svelte Flow computes it
 * for wheel zoom: trackpads give smooth small deltas, mice bigger notches.
 */
export function pinchWheelFactor(deltaY: number, deltaMode = 0): number {
  const pixels = deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * 400 : deltaY;
  return 2 ** (-pixels * 0.002);
}

/**
 * `viewport` zoomed by `factor` around `at` (in board pixels), keeping the
 * board point under `at` where it is and staying within the board's zoom
 * limits.
 */
export function zoomViewportAt(
  viewport: BoardViewport,
  factor: number,
  at: { x: number; y: number },
): BoardViewport {
  const zoom = Math.min(BOARD_MAX_ZOOM, Math.max(BOARD_MIN_ZOOM, viewport.zoom * factor));
  const k = zoom / viewport.zoom;
  return { zoom, x: at.x - (at.x - viewport.x) * k, y: at.y - (at.y - viewport.y) * k };
}

/**
 * `nodes` with their groups worked out again from where they are now (after
 * a drag or a resize): each card's parent and relative position, parents
 * first. Nothing else on a node changes, and no card moves on the board.
 */
export function reparent(nodes: readonly FlowNode[]): FlowNode[] {
  const abs = absolutePositions(nodes);
  const boxes = nodes.map((n) => {
    const pos = abs.get(n.id) ?? n.position;
    return { node: n, card: { ...n.data.card, id: n.id, x: pos.x, y: pos.y, ...size(n) } as CanvasCard };
  });
  const byId = new Map(boxes.map((b) => [b.node.id, b.card]));
  const parents = groupParents(boxes.map((b) => b.card));
  return flowOrder(boxes, (b) => b.card).map(({ node, card }) => {
    const parentId = parents.get(node.id);
    const parent = parentId ? byId.get(parentId) : undefined;
    const next: FlowNode = { ...node, position: { x: card.x - (parent?.x ?? 0), y: card.y - (parent?.y ?? 0) } };
    if (parentId) next.parentId = parentId;
    else delete next.parentId;
    return next;
  });
}
