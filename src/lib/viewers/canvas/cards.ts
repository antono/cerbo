/**
 * What the canvas editor shows on its cards and edges and how it changes the
 * board (spec `canvas-editor`), apart from the components so it can be
 * tested: colours, object cards, edge labels, where a new card goes, which
 * sides an edge without stored sides joins, and deleting cards.
 */

import { objectUuidInVault } from '../../cerbo-uri';
import type { PrefixMap } from '../../mention-plugin';
import type { CardType, Side } from './canvas';
import { absolutePositions, reparent, type FlowEdge, type FlowNode } from './flow';

// ── Colours ──────────────────────────────────────────────────────────────────

/**
 * The six preset colours of JSON Canvas (`"1"` red, `"2"` orange, `"3"`
 * yellow, `"4"` green, `"5"` cyan, `"6"` purple), as the CSS variables the
 * canvas viewer defines for the light and the dark theme.
 */
export const PRESET_COLORS: Readonly<Record<string, string>> = {
  '1': 'var(--canvas-color-1)',
  '2': 'var(--canvas-color-2)',
  '3': 'var(--canvas-color-3)',
  '4': 'var(--canvas-color-4)',
  '5': 'var(--canvas-color-5)',
  '6': 'var(--canvas-color-6)',
};

const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

/** The CSS colour of a stored `color`: a preset's variable, a hex colour as is, else none. */
export function colorValue(color: unknown): string | null {
  if (typeof color !== 'string') return null;
  if (color in PRESET_COLORS) return PRESET_COLORS[color];
  return HEX.test(color) ? color : null;
}

// ── Object cards ─────────────────────────────────────────────────────────────

/** The object a `file` card names: its uuid when it is an object of this vault, else null. */
export function fileUuid(file: unknown, vaultId: string | null | undefined): string | null {
  return typeof file === 'string' ? objectUuidInVault(file, vaultId) : null;
}

/** The longest start of a note an object card shows. */
export const EXCERPT_CHARS = 280;

/**
 * The start of a note's text as an object card shows it: plain text, the
 * first heading left out when it only repeats the title, at most `max`
 * characters (cut at a word, with an ellipsis).
 */
export function excerpt(markdown: string, title: string, max = EXCERPT_CHARS): string {
  let text = markdown.replace(/^---\n[\s\S]*?\n---\n/, '');
  const first = /^\s*#\s+(.*)\n?/.exec(text);
  if (first && first[1].trim() === title.trim()) text = text.slice(first[0].length);
  text = text
    .replace(/```[\s\S]*?(```|$)/g, ' ')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, ' ')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[\[([^\]|]*)(?:\|([^\]]*))?\]\]/g, (_m, target: string, label?: string) => label ?? target)
    .replace(/^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)/gm, '')
    .replace(/[*_~`]+/g, '')
    .replace(/\s+/g, ' ')
    .trim();
  if (text.length <= max) return text;
  const cut = text.slice(0, max);
  const space = cut.lastIndexOf(' ');
  return `${(space > max * 0.6 ? cut.slice(0, space) : cut).trimEnd()}…`;
}

// ── Edge labels ──────────────────────────────────────────────────────────────

/**
 * The property a label names when it is one (design D3), by the same rule as
 * core's `edge_predicate`: a full `http(s)://` IRI, bare or in `<…>`, or
 * `prefix:local` with a prefix the vault knows and a local part without
 * spaces, expanded. Null for a plain label ("note: see"), which adds nothing
 * to the graph.
 */
export function labelIri(label: unknown, prefixes: PrefixMap | null | undefined): string | null {
  if (typeof label !== 'string') return null;
  const text = label.trim();
  const bare = text.startsWith('<') && text.endsWith('>') ? text.slice(1, -1) : text;
  if (bare.startsWith('http://') || bare.startsWith('https://')) {
    return /^\S+$/.test(bare) && !/[<>"{}|^`\\]/.test(bare) ? bare : null;
  }
  const colon = text.indexOf(':');
  if (colon <= 0 || !prefixes) return null;
  const prefix = text.slice(0, colon);
  const local = text.slice(colon + 1);
  if (local === '' || /\s/.test(local)) return null;
  const namespace = Object.hasOwn(prefixes, prefix) ? prefixes[prefix] : undefined;
  return namespace ? namespace + local : null;
}

// ── New cards ────────────────────────────────────────────────────────────────

/** The size a new card of each kind starts with, in pixels. */
export const CARD_SIZE: Readonly<Record<Exclude<CardType, 'group'>, { width: number; height: number }>> = {
  text: { width: 250, height: 60 },
  file: { width: 320, height: 200 },
  link: { width: 320, height: 100 },
};

/** The height a new text card needs for `text`: a line per line, within 60–400 px. */
export function textCardHeight(text: string): number {
  const lines = text.split('\n').reduce((n, line) => n + Math.max(1, Math.ceil(line.length / 32)), 0);
  return Math.min(400, Math.max(CARD_SIZE.text.height, 24 * lines + 36));
}

/** A box of `size` whose middle is `center`, in whole pixels. */
export function centeredBox(
  center: { x: number; y: number },
  size: { width: number; height: number },
): { x: number; y: number; width: number; height: number } {
  return {
    x: Math.round(center.x - size.width / 2),
    y: Math.round(center.y - size.height / 2),
    width: size.width,
    height: size.height,
  };
}

/**
 * The web address a link card stores for what was typed: as typed when it
 * has a scheme, else `https://` before it; null when nothing or a space was
 * typed.
 */
export function normalizeUrl(input: string): string | null {
  const text = input.trim();
  if (text === '' || /\s/.test(text)) return null;
  return /^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`;
}

// ── Edges ────────────────────────────────────────────────────────────────────

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * The sides an edge with no stored sides joins (as Obsidian draws it): the
 * sides that face each other, across the larger of the horizontal and the
 * vertical distance between the cards' middles.
 */
export function facingSides(from: Box, to: Box): { from: Side; to: Side } {
  const dx = to.x + to.width / 2 - (from.x + from.width / 2);
  const dy = to.y + to.height / 2 - (from.y + from.height / 2);
  if (Math.abs(dx) >= Math.abs(dy)) return dx >= 0 ? { from: 'right', to: 'left' } : { from: 'left', to: 'right' };
  return dy >= 0 ? { from: 'bottom', to: 'top' } : { from: 'top', to: 'bottom' };
}

/** The middle of side `side` of `box`. */
export function sidePoint(box: Box, side: Side): { x: number; y: number } {
  switch (side) {
    case 'top':
      return { x: box.x + box.width / 2, y: box.y };
    case 'right':
      return { x: box.x + box.width, y: box.y + box.height / 2 };
    case 'bottom':
      return { x: box.x + box.width / 2, y: box.y + box.height };
    case 'left':
      return { x: box.x, y: box.y + box.height / 2 };
  }
}

// ── Deleting ─────────────────────────────────────────────────────────────────

/**
 * The board without the cards `cardIds` and the edges `edgeIds`, and without
 * every edge of a removed card (spec "Changing cards"). A removed group takes
 * only itself: the cards inside it stay where they are on the board and
 * join the group around them, if any.
 */
export function withoutElements(
  nodes: readonly FlowNode[],
  edges: readonly FlowEdge[],
  cardIds: ReadonlySet<string>,
  edgeIds: ReadonlySet<string>,
): { nodes: FlowNode[]; edges: FlowEdge[] } {
  const abs = absolutePositions(nodes);
  const kept = nodes
    .filter((n) => !cardIds.has(n.id))
    .map((n): FlowNode => {
      // Positions on the board, so no card moves when its parent goes.
      const next: FlowNode = { ...n, position: abs.get(n.id) ?? n.position };
      delete next.parentId;
      return next;
    });
  return {
    nodes: reparent(kept),
    edges: edges.filter((e) => !edgeIds.has(e.id) && !cardIds.has(e.source) && !cardIds.has(e.target)),
  };
}
