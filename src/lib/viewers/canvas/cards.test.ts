import { describe, expect, it } from 'vitest';
import type { CanvasBoard } from './canvas';
import {
  centeredBox,
  colorValue,
  excerpt,
  facingSides,
  fileUuid,
  labelIri,
  normalizeUrl,
  sidePoint,
  textCardHeight,
  withoutElements,
} from './cards';
import { boardOps, canvasToFlow } from './flow';

const UUID = '0137ab00-0000-4000-8000-000000000137';
const VAULT = 'aaaaaaaa-0000-4000-8000-000000000137';

describe('colorValue', () => {
  it('maps presets to the viewer variables and keeps hex colours', () => {
    expect(colorValue('1')).toBe('var(--canvas-color-1)');
    expect(colorValue('6')).toBe('var(--canvas-color-6)');
    expect(colorValue('#ff0000')).toBe('#ff0000');
    expect(colorValue('#F00')).toBe('#F00');
  });

  it('ignores anything else', () => {
    expect(colorValue(undefined)).toBeNull();
    expect(colorValue('7')).toBeNull();
    expect(colorValue('red; background: url(x)')).toBeNull();
    expect(colorValue(137)).toBeNull();
  });
});

describe('fileUuid', () => {
  it('reads the object of this vault', () => {
    expect(fileUuid(`cerbo:///${UUID}`, VAULT)).toBe(UUID);
    expect(fileUuid(`cerbo://${VAULT}/${UUID}`, VAULT)).toBe(UUID);
  });

  it('is null for paths, other vaults and junk', () => {
    expect(fileUuid('Notes/Ann.md', VAULT)).toBeNull();
    expect(fileUuid(`cerbo://bbbbbbbb-0000-4000-8000-000000000137/${UUID}`, VAULT)).toBeNull();
    expect(fileUuid(undefined, VAULT)).toBeNull();
  });
});

describe('excerpt', () => {
  it('drops a first heading that repeats the title and the markup', () => {
    const md = '# Dashin\n\nMet **Ann** at [the fair](https://example.org).\n\n- [ ] call [[Bob|him]]\n';
    expect(excerpt(md, 'Dashin')).toBe('Met Ann at the fair. call him');
  });

  it('keeps a first heading that is not the title', () => {
    expect(excerpt('# Plan\n\nStep one', 'Dashin')).toBe('Plan Step one');
  });

  it('cuts long text at a word', () => {
    const text = 'word '.repeat(137);
    const out = excerpt(text, '', 40);
    expect(out.length).toBeLessThanOrEqual(41);
    expect(out.endsWith('word…')).toBe(true);
  });
});

describe('labelIri', () => {
  const prefixes = { schema: 'https://schema.org/' };

  it('expands a CURIE with a known prefix and keeps a full IRI', () => {
    expect(labelIri('schema:author', prefixes)).toBe('https://schema.org/author');
    expect(labelIri('https://example.org/p', null)).toBe('https://example.org/p');
  });

  it('is null for plain labels and unknown prefixes', () => {
    expect(labelIri('note: see', prefixes)).toBeNull();
    expect(labelIri('note:see', prefixes)).toBeNull();
    expect(labelIri('causes', prefixes)).toBeNull();
    expect(labelIri(undefined, prefixes)).toBeNull();
  });

  // The cases of core's `a_plain_or_unknown_label_adds_nothing` and
  // `edge_predicate`: the editor draws as typed exactly what the graph links.
  it('follows core edge_predicate', () => {
    const vault = { ...prefixes, ex: 'https://example.org/ex#' };
    for (const label of ['depends on', 'Note: later', 'nope:thing', 'schema:has part', 'schema:', '']) {
      expect(labelIri(label, vault), label).toBeNull();
    }
    expect(labelIri('ex:знает', vault)).toBe('https://example.org/ex#знает');
    expect(labelIri('<https://schema.org/author>', null)).toBe('https://schema.org/author');
    expect(labelIri(' http://xmlns.com/foaf/0.1/knows ', null)).toBe('http://xmlns.com/foaf/0.1/knows');
    expect(labelIri('https://example.org/a b', null)).toBeNull();
  });
});

describe('new cards', () => {
  it('centre a box on a point in whole pixels', () => {
    expect(centeredBox({ x: 137.4, y: 0 }, { width: 250, height: 60 })).toEqual({ x: 12, y: -30, width: 250, height: 60 });
  });

  it('grow text cards with their lines, within limits', () => {
    expect(textCardHeight('Idea')).toBe(60);
    expect(textCardHeight('a\nb\nc\nd')).toBe(132);
    expect(textCardHeight('x\n'.repeat(137))).toBe(400);
  });

  it('give a typed address a scheme', () => {
    expect(normalizeUrl(' example.org ')).toBe('https://example.org');
    expect(normalizeUrl('http://example.org/a')).toBe('http://example.org/a');
    expect(normalizeUrl('mailto:ann@example.org')).toBe('mailto:ann@example.org');
    expect(normalizeUrl('')).toBeNull();
    expect(normalizeUrl('two words')).toBeNull();
  });
});

describe('facingSides', () => {
  const a = { x: 0, y: 0, width: 100, height: 100 };

  it('joins the sides that face each other', () => {
    expect(facingSides(a, { x: 300, y: 20, width: 100, height: 100 })).toEqual({ from: 'right', to: 'left' });
    expect(facingSides(a, { x: -300, y: 20, width: 100, height: 100 })).toEqual({ from: 'left', to: 'right' });
    expect(facingSides(a, { x: 20, y: 300, width: 100, height: 100 })).toEqual({ from: 'bottom', to: 'top' });
    expect(facingSides(a, { x: 20, y: -300, width: 100, height: 100 })).toEqual({ from: 'top', to: 'bottom' });
  });

  it('gives the middle of a side', () => {
    expect(sidePoint(a, 'right')).toEqual({ x: 100, y: 50 });
    expect(sidePoint(a, 'top')).toEqual({ x: 50, y: 0 });
  });
});

describe('withoutElements', () => {
  function board(): CanvasBoard {
    return {
      nodes: [
        { id: 'g', type: 'group', x: 100, y: 100, width: 600, height: 400, color: '1' },
        { id: 'a', type: 'text', x: 137, y: 137, width: 100, height: 60, text: 'A' },
        { id: 'b', type: 'text', x: 400, y: 137, width: 100, height: 60, text: 'B' },
        { id: 'c', type: 'text', x: 900, y: 137, width: 100, height: 60, text: 'C' },
      ],
      edges: [
        { id: 'ab', fromNode: 'a', toNode: 'b' },
        { id: 'bc', fromNode: 'b', toNode: 'c' },
        { id: 'ca', fromNode: 'c', toNode: 'a' },
      ],
    };
  }

  it('removes a card with its edges and nothing else', () => {
    const base = board();
    const { nodes, edges } = canvasToFlow(base);
    const after = withoutElements(nodes, edges, new Set(['a']), new Set());
    expect(after.edges.map((e) => e.id)).toEqual(['bc']);
    expect(boardOps(base, after.nodes, after.edges)).toEqual([{ kind: 'removeNode', id: 'a' }]);
  });

  it('removes a group alone, its cards stay where they are', () => {
    const base = board();
    const { nodes, edges } = canvasToFlow(base);
    const after = withoutElements(nodes, edges, new Set(['g']), new Set());
    expect(after.nodes.find((n) => n.id === 'a')).toMatchObject({ position: { x: 137, y: 137 } });
    expect(after.nodes.find((n) => n.id === 'a')?.parentId).toBeUndefined();
    expect(boardOps(base, after.nodes, after.edges)).toEqual([{ kind: 'removeNode', id: 'g' }]);
  });

  it('removes a chosen edge', () => {
    const base = board();
    const { nodes, edges } = canvasToFlow(base);
    const after = withoutElements(nodes, edges, new Set(), new Set(['bc']));
    expect(boardOps(base, after.nodes, after.edges)).toEqual([{ kind: 'removeEdge', id: 'bc' }]);
  });
});
