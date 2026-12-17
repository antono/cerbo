import { describe, expect, it } from 'vitest';
import {
  buildTree,
  cardOf,
  filterTree,
  initialExpanded,
  LARGE_VOCABULARY,
  revealKeys,
  schemaOf,
  shortName,
  visibleRows,
  type OntologyData,
  type VocabTerm,
} from './ontology';

const NS = 'cerbo:///00000000-0000-4000-8000-000000000137#';
const SCHEMA = 'https://schema.org/';

function cls(name: string, parents: string[] = [], label: string | null = null): VocabTerm {
  return { iri: NS + name, name: `my:${name}`, label, parents };
}

function vocab(over: Partial<OntologyData> = {}): OntologyData {
  return {
    uuid: '00000000-0000-4000-8000-000000000137',
    title: 'Kitchen',
    prefix: 'my',
    namespace: NS,
    source: null,
    vaultOwned: true,
    warning: null,
    description: null,
    label: null,
    classes: [
      cls('Dish', [], 'Dish'),
      cls('Soup', [NS + 'Dish'], 'Soup'),
      cls('Stew', [NS + 'Dish', NS + 'Comfort']),
      cls('Comfort'),
      cls('Idea', [`${SCHEMA}CreativeWork`]),
      cls('Food'),
    ],
    properties: [
      { iri: NS + 'ingredient', name: 'my:ingredient', parents: [], kind: 'object', domain: [NS + 'Dish'], range: [NS + 'Food'] },
      { iri: NS + 'weight', name: 'my:weight', parents: [], kind: 'datatype', domain: [NS + 'Dish'], range: ['http://www.w3.org/2001/XMLSchema#decimal'] },
    ],
    external: [
      { iri: `${SCHEMA}CreativeWork`, name: 'schema:CreativeWork' },
      { iri: 'http://www.w3.org/2001/XMLSchema#decimal', name: 'xsd:decimal' },
    ],
    ...over,
  };
}

const names = (rows: { node: { name: string }; depth: number }[]) => rows.map((r) => `${'  '.repeat(r.depth)}${r.node.name}`);

describe('class tree', () => {
  it('nests by subclass, repeats a class with two parents, groups external parents last', () => {
    const roots = buildTree(vocab());
    expect(names(visibleRows(roots, new Set(), true))).toEqual([
      'my:Comfort',
      '  my:Stew',
      'my:Dish',
      '  my:Soup',
      '  my:Stew',
      'my:Food',
      'schema:CreativeWork',
      '  my:Idea',
    ]);
    expect(roots.at(-1)!.external).toBe(true);
  });

  it('survives a subclass cycle', () => {
    const roots = buildTree(vocab({ classes: [cls('A', [NS + 'B']), cls('B', [NS + 'A']), cls('C')] }));
    expect(names(visibleRows(roots, new Set(), true))).toEqual(['my:C']);
  });

  it('starts open for a small vocabulary and closed for a large one', () => {
    const roots = buildTree(vocab());
    expect(visibleRows(roots, initialExpanded(roots, 6)).length).toBe(8);
    expect(visibleRows(roots, initialExpanded(roots, LARGE_VOCABULARY + 1)).length).toBe(4);
  });

  it('search keeps matches and their ancestors', () => {
    const roots = filterTree(buildTree(vocab()), 'sou');
    expect(names(visibleRows(roots, new Set(), true))).toEqual(['my:Dish', '  my:Soup']);
    expect(filterTree(buildTree(vocab()), 'creative')).toEqual([]);
  });

  it('reveals a nested class', () => {
    const roots = buildTree(vocab());
    expect(revealKeys(roots, NS + 'Soup')).toEqual([NS + 'Dish']);
  });
});

describe('card', () => {
  it('shows parents, subclasses, properties and pages of a class', () => {
    const card = cardOf(vocab(), NS + 'Dish', { [NS + 'Dish']: ['p1'] })!;
    expect(card.kind).toBe('class');
    expect(card.children.map((c) => c.name)).toEqual(['my:Soup', 'my:Stew']);
    expect(card.properties.map((p) => `${p.name}→${p.range.map((r) => r.name).join(',')}`)).toEqual([
      'my:ingredient→my:Food',
      'my:weight→xsd:decimal',
    ]);
    expect(card.pages).toEqual(['p1']);
  });

  it('shows domain and range of a property, and names external parents', () => {
    const prop = cardOf(vocab(), NS + 'ingredient')!;
    expect(prop.kind).toBe('property');
    expect(prop.domain.map((d) => d.name)).toEqual(['my:Dish']);
    const idea = cardOf(vocab(), NS + 'Idea')!;
    expect(idea.parents).toEqual([{ iri: `${SCHEMA}CreativeWork`, name: 'schema:CreativeWork', external: true }]);
    expect(cardOf(vocab(), 'https://nowhere.org/X')).toBeNull();
  });
});

describe('schema', () => {
  it('draws subclass and object-property edges, not datatype ones', () => {
    const s = schemaOf(vocab(), null, false);
    expect(s.partial).toBe(false);
    const edges = s.edges.map((e) => `${e.kind}:${shortName(e.source.slice(NS.length), null)}>${e.target.replace(NS, '').replace(SCHEMA, 'schema:')}${e.label ? `(${e.label})` : ''}`);
    expect(edges).toContain('subclass:Soup>Dish');
    expect(edges).toContain('subclass:Idea>schema:CreativeWork');
    expect(edges).toContain('property:Dish>Food(ingredient)');
    expect(edges.some((e) => e.includes('weight'))).toBe(false);
    const creative = s.nodes.find((n) => n.id === `${SCHEMA}CreativeWork`)!;
    expect(creative).toEqual({ id: `${SCHEMA}CreativeWork`, label: 'schema:CreativeWork', external: true });
    expect(s.nodes.find((n) => n.id === NS + 'Soup')!.label).toBe('Soup');
  });

  it('shows a neighbourhood of two steps in a large vocabulary', () => {
    const chain = Array.from({ length: LARGE_VOCABULARY + 10 }, (_, i) => cls(`C${i}`, i === 0 ? [] : [`${NS}C${i - 1}`]));
    const big = vocab({ classes: chain, properties: [], external: [] });
    const s = schemaOf(big, `${NS}C50`, false);
    expect(s.partial).toBe(true);
    expect(s.nodes.map((n) => n.label).sort()).toEqual(['C48', 'C49', 'C50', 'C51', 'C52']);
    expect(schemaOf(big, `${NS}C50`, true).nodes.length).toBe(LARGE_VOCABULARY + 10);
  });
});
