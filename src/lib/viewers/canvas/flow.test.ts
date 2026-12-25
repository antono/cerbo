import { describe, expect, it } from 'vitest';
import type { CanvasBoard, CanvasCard } from './canvas';
import { isStale, newId, STALE_VERSION } from './canvas';
import {
  BOARD_MAX_ZOOM,
  BOARD_MIN_ZOOM,
  boardOps,
  canvasToFlow,
  flowToCanvas,
  groupParents,
  pinchWheelFactor,
  reparent,
  zoomViewportAt,
  type FlowEdge,
  type FlowNode,
} from './flow';

const OBJECT = 'cerbo:///0137ab00-0000-4000-8000-000000000137';

/** A board with a red group holding two cards, a card outside, edges and unknown fields. */
function board(): CanvasBoard {
  return {
    nodes: [
      { id: 'idea', type: 'text', x: 137.5, y: 40.25, width: 250, height: 60, text: 'Idea', future: { a: 1 } },
      { id: 'g', type: 'group', x: 100, y: 0, width: 600, height: 400, color: '1', label: 'Inbox' },
      { id: 'ann', type: 'file', x: 400, y: 100, width: 200, height: 137, file: OBJECT },
      { id: 'web', type: 'link', x: 900, y: 0, width: 300, height: 200, url: 'https://example.org' },
    ],
    edges: [
      { id: 'e1', fromNode: 'idea', fromSide: 'right', toNode: 'ann', toSide: 'left', label: 'schema:about' },
      { id: 'e2', fromNode: 'ann', toNode: 'web', toEnd: 'none', fromEnd: 'arrow', color: '#ff0000', x_note: true },
    ],
  };
}

const node = (nodes: FlowNode[], id: string) => nodes.find((n) => n.id === id)!;

describe('canvasToFlow', () => {
  it('puts cards inside a group under it, with positions relative to it', () => {
    const { nodes } = canvasToFlow(board());
    expect(nodes.map((n) => n.id)).toEqual(['g', 'idea', 'ann', 'web']);
    expect(node(nodes, 'ann')).toMatchObject({ parentId: 'g', position: { x: 300, y: 100 }, type: 'file' });
    expect(node(nodes, 'idea')).toMatchObject({ parentId: 'g', position: { x: 37.5, y: 40.25 } });
    expect(node(nodes, 'web').parentId).toBeUndefined();
    expect(node(nodes, 'g')).toMatchObject({ width: 600, height: 400, data: { card: { color: '1', label: 'Inbox' } } });
  });

  it('maps sides to handles, ends to markers and keeps labels', () => {
    const { edges } = canvasToFlow(board());
    expect(edges[0]).toMatchObject({ source: 'idea', target: 'ann', sourceHandle: 'right', targetHandle: 'left', label: 'schema:about', markerEnd: 'arrowclosed' });
    expect(edges[0].markerStart).toBeUndefined();
    expect(edges[1]).toMatchObject({ markerStart: 'arrowclosed' });
    expect(edges[1].markerEnd).toBeUndefined();
    expect(edges[1].sourceHandle).toBeUndefined();
  });

  it('nests a smaller group in a larger one, never two equal groups in each other', () => {
    const cards: CanvasCard[] = [
      { id: 'inner', type: 'group', x: 10, y: 10, width: 100, height: 100 },
      { id: 'outer', type: 'group', x: 0, y: 0, width: 500, height: 500 },
      { id: 'twin', type: 'group', x: 10, y: 10, width: 100, height: 100 },
      { id: 'card', type: 'text', x: 20, y: 20, width: 10, height: 10, text: '' },
    ];
    const parents = groupParents(cards);
    expect(parents.get('inner')).toBe('outer');
    expect(parents.get('twin')).toBe('outer');
    expect(parents.get('outer')).toBeUndefined();
    expect(['inner', 'twin']).toContain(parents.get('card'));
    const { nodes } = canvasToFlow({ nodes: cards, edges: [] });
    expect(nodes[0].id).toBe('outer');
  });
});

describe('flowToCanvas', () => {
  it('gives back the same board when nothing was edited', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    expect(flowToCanvas(b, nodes, edges)).toEqual(board());
  });
});

describe('boardOps', () => {
  it('gives no operations when nothing was edited', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    expect(boardOps(b, nodes, edges)).toEqual([]);
  });

  it('gives no operations for an empty board', () => {
    const empty = { nodes: [], edges: [] };
    expect(boardOps(empty, [], [])).toEqual([]);
  });

  it('turns a move into one updateNode with whole pixels', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const moved = nodes.map((n) => (n.id === 'web' ? { ...n, position: { x: 1000.4, y: 137 } } : n));
    expect(boardOps(b, moved, edges)).toEqual([{ kind: 'updateNode', id: 'web', fields: { x: 1000, y: 137 } }]);
  });

  it('moves the cards inside a group with it', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const moved = nodes.map((n) => (n.id === 'g' ? { ...n, position: { x: 110, y: 0 } } : n));
    expect(boardOps(b, moved, edges)).toEqual([
      { kind: 'updateNode', id: 'g', fields: { x: 110 } },
      { kind: 'updateNode', id: 'idea', fields: { x: 148 } },
      { kind: 'updateNode', id: 'ann', fields: { x: 410 } },
    ]);
  });

  it('saves a resize as width and height', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const resized = nodes.map((n) => (n.id === 'idea' ? { ...n, width: 300, height: 90 } : n));
    expect(boardOps(b, resized, edges)).toEqual([{ kind: 'updateNode', id: 'idea', fields: { width: 300, height: 90 } }]);
  });

  it('turns a deleted card into removeNode, without removing its edges again', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const left = nodes.filter((n) => n.id !== 'ann');
    const leftEdges = edges.filter((e) => e.source !== 'ann' && e.target !== 'ann');
    expect(boardOps(b, left, leftEdges)).toEqual([{ kind: 'removeNode', id: 'ann' }]);
    // Edges Svelte Flow has not dropped yet go with the card too.
    expect(boardOps(b, left, edges.filter((e) => e.id !== 'e2'))).toEqual([{ kind: 'removeNode', id: 'ann' }]);
  });

  it('turns a deleted edge into removeEdge', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    expect(boardOps(b, nodes, edges.slice(1))).toEqual([{ kind: 'removeEdge', id: 'e1' }]);
  });

  it('adds a new edge with the sides of the handles it was drawn between', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const drawn: FlowEdge = { id: 'e3', source: 'web', target: 'idea', sourceHandle: 'bottom', targetHandle: 'top' };
    expect(boardOps(b, nodes, [...edges, drawn])).toEqual([
      { kind: 'addEdge', edge: { id: 'e3', fromNode: 'web', fromSide: 'bottom', toNode: 'idea', toSide: 'top' } },
    ]);
  });

  it('adds a new card, then the edge to it', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const card: CanvasCard = { id: 'n', type: 'text', x: 0, y: 500, width: 250, height: 60, text: 'New' };
    const added: FlowNode = { id: 'n', type: 'text', position: { x: 0, y: 500 }, width: 250, height: 60, data: { card } };
    const edge: FlowEdge = { id: 'e3', source: 'n', target: 'web', sourceHandle: 'right', targetHandle: 'left' };
    expect(boardOps(b, [...nodes, added], [...edges, edge])).toEqual([
      { kind: 'addNode', node: card },
      { kind: 'addEdge', edge: { id: 'e3', fromNode: 'n', fromSide: 'right', toNode: 'web', toSide: 'left' } },
    ]);
  });

  it('sends changed text and a removed field as null, and keeps unknown fields', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const edited = nodes.map((n) =>
      n.id === 'idea' ? { ...n, data: { card: { ...n.data.card, text: 'Better idea', future: undefined } } } : n,
    );
    expect(boardOps(b, edited, edges)).toEqual([{ kind: 'updateNode', id: 'idea', fields: { text: 'Better idea', future: null } }]);
  });

  it('edits an edge label and keeps its other fields', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const edited = edges.map((e) => (e.id === 'e2' ? { ...e, data: { edge: { ...e.data!.edge, label: 'schema:author' } } } : e));
    expect(boardOps(b, nodes, edited)).toEqual([{ kind: 'updateEdge', id: 'e2', fields: { label: 'schema:author' } }]);
    const saved = flowToCanvas(b, nodes, edited).edges[1];
    expect(saved).toEqual({ ...b.edges[1], label: 'schema:author' });
  });

  it('moves an edge end to another card and side', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const moved = edges.map((e) => (e.id === 'e1' ? { ...e, target: 'web', targetHandle: 'top' } : e));
    expect(boardOps(b, nodes, moved)).toEqual([{ kind: 'updateEdge', id: 'e1', fields: { toNode: 'web', toSide: 'top' } }]);
  });

  it('leaves the group and its colour alone when a card next to it moves', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    const moved = nodes.map((n) => (n.id === 'ann' ? { ...n, position: { x: 320, y: 100 } } : n));
    const ops = boardOps(b, moved, edges);
    expect(ops).toEqual([{ kind: 'updateNode', id: 'ann', fields: { x: 420 } }]);
    expect(flowToCanvas(b, moved, edges).nodes[1]).toEqual(b.nodes[1]);
  });
});

describe('reparent', () => {
  it('takes a card dragged out of a group out of it, without moving it', () => {
    const b = board();
    const { nodes, edges } = canvasToFlow(b);
    // Dragged 600px right, relative to the group: now at x 1000 on the board.
    const dragged = nodes.map((n) => (n.id === 'ann' ? { ...n, position: { x: 900, y: 100 } } : n));
    const after = reparent(dragged);
    expect(node(after, 'ann').parentId).toBeUndefined();
    expect(node(after, 'ann').position).toEqual({ x: 1000, y: 100 });
    expect(boardOps(b, after, edges)).toEqual(boardOps(b, dragged, edges));
  });

  it('puts a card dropped into a group under it', () => {
    const b = board();
    const { nodes } = canvasToFlow(b);
    const dropped = nodes.map((n) => (n.id === 'web' ? { ...n, position: { x: 150, y: 150 }, width: 100, height: 100 } : n));
    const after = reparent(dropped);
    expect(node(after, 'web')).toMatchObject({ parentId: 'g', position: { x: 50, y: 150 } });
    expect(after.findIndex((n) => n.id === 'g')).toBeLessThan(after.findIndex((n) => n.id === 'web'));
  });
});

describe('zoomViewportAt', () => {
  it('keeps the board point under the pointer fixed while zooming', () => {
    const viewport = { x: 20, y: -10, zoom: 1 };
    const at = { x: 137, y: 70 };
    const flowPoint = { x: (at.x - viewport.x) / viewport.zoom, y: (at.y - viewport.y) / viewport.zoom };
    const next = zoomViewportAt(viewport, 2, at);
    expect(next.zoom).toBe(2);
    expect(next.x + flowPoint.x * next.zoom).toBeCloseTo(at.x);
    expect(next.y + flowPoint.y * next.zoom).toBeCloseTo(at.y);
  });

  it('clamps to the board zoom limits', () => {
    expect(zoomViewportAt({ x: 0, y: 0, zoom: 1 }, 1000, { x: 0, y: 0 }).zoom).toBe(BOARD_MAX_ZOOM);
    expect(zoomViewportAt({ x: 0, y: 0, zoom: 1 }, 0.00001, { x: 0, y: 0 }).zoom).toBe(BOARD_MIN_ZOOM);
  });

  it('turns a pinch or Ctrl+wheel delta into a zoom factor', () => {
    expect(pinchWheelFactor(-100)).toBeGreaterThan(1);
    expect(pinchWheelFactor(100)).toBeLessThan(1);
    expect(pinchWheelFactor(0)).toBe(1);
    // Line mode (16px per line) and page mode (400px per page) are normalized.
    expect(pinchWheelFactor(-1, 1)).toBeCloseTo(pinchWheelFactor(-16));
    expect(pinchWheelFactor(-1, 2)).toBeCloseTo(pinchWheelFactor(-400));
  });
});

describe('canvas helpers', () => {
  it('makes ids of 16 hex digits', () => {
    expect(newId()).toMatch(/^[0-9a-f]{16}$/);
    expect(newId()).not.toBe(newId());
  });

  it('knows a refused stale version', () => {
    expect(isStale(`${STALE_VERSION}: canvas x is at version 137, not 1`)).toBe(true);
    expect(isStale('edge "x": its toNode "ghost" is not on the canvas')).toBe(false);
  });
});
