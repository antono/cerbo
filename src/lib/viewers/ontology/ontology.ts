/**
 * What the ontology viewer shows (spec `ontology-viewer`), as pure functions
 * of the data `ontology_read` returns: the class tree, search, a card, and
 * the nodes and edges of the schema.
 */

/** A class or property, as core `VocabTerm`. */
export interface VocabTerm {
  iri: string;
  /** Compact name: `schema:Place`, or the local name. */
  name: string;
  label?: string | null;
  comment?: string | null;
  parents: string[];
  /** For a property: `object`, `datatype`, `annotation` or `property`. */
  kind?: string;
  domain?: string[];
  range?: string[];
}

export interface ExternalTerm {
  iri: string;
  name: string;
}

/** An Ontology object, as `ontology_read` returns it (core `OntologyData`). */
export interface OntologyData {
  uuid: string;
  title: string;
  prefix: string | null;
  namespace: string | null;
  source: string | null;
  vaultOwned: boolean;
  warning: string | null;
  description: string | null;
  label: string | null;
  classes: VocabTerm[];
  properties: VocabTerm[];
  external: ExternalTerm[];
}

/** `{class IRI: [page UUID…]}`, as `ontology_usage` returns it. */
export type Usage = Record<string, string[]>;

/** Past this many classes the tree starts collapsed and the schema shows a neighbourhood. */
export const LARGE_VOCABULARY = 150;

/** One row of the class tree. A class with several parents has a node under each. */
export interface TreeNode {
  /** Unique in the tree: the IRIs from the root down, joined by `>`. */
  key: string;
  iri: string;
  name: string;
  label: string | null;
  /** A parent the vocabulary does not declare: a group, not a class of its own. */
  external: boolean;
  children: TreeNode[];
}

function byName(a: { name: string }, b: { name: string }): number {
  return a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });
}

/** The class hierarchy as a forest: declared roots, then one group per external parent. */
export function buildTree(data: Pick<OntologyData, 'classes' | 'external'>): TreeNode[] {
  const classes = new Map(data.classes.map((c) => [c.iri, c]));
  const externalName = new Map(data.external.map((e) => [e.iri, e.name]));
  const children = new Map<string, VocabTerm[]>();
  const roots: VocabTerm[] = [];
  const groups = new Map<string, VocabTerm[]>();
  for (const c of data.classes) {
    const declared = c.parents.filter((p) => classes.has(p) && p !== c.iri);
    for (const p of declared) {
      const list = children.get(p) ?? [];
      list.push(c);
      children.set(p, list);
    }
    if (declared.length > 0) continue;
    const outside = c.parents.filter((p) => !classes.has(p));
    if (outside.length === 0) roots.push(c);
    for (const p of outside) {
      const list = groups.get(p) ?? [];
      list.push(c);
      groups.set(p, list);
    }
  }

  const node = (c: VocabTerm, path: string, seen: Set<string>): TreeNode => {
    const key = path ? `${path}>${c.iri}` : c.iri;
    const inner = new Set(seen).add(c.iri);
    const kids = (children.get(c.iri) ?? []).filter((k) => !inner.has(k.iri)).sort(byName);
    return {
      key,
      iri: c.iri,
      name: c.name,
      label: c.label ?? null,
      external: false,
      children: kids.map((k) => node(k, key, inner)),
    };
  };

  const out = roots.sort(byName).map((c) => node(c, '', new Set()));
  const groupNodes = [...groups.entries()]
    .map(([iri, members]) => ({ iri, name: externalName.get(iri) ?? iri, members }))
    .sort(byName)
    .map(({ iri, name, members }) => ({
      key: `ext:${iri}`,
      iri,
      name,
      label: null,
      external: true,
      children: members.sort(byName).map((c) => node(c, `ext:${iri}`, new Set())),
    }));
  return [...out, ...groupNodes];
}

/** Whether `term` matches the search `query` by name or label. */
export function matches(term: { name: string; label?: string | null }, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return term.name.toLowerCase().includes(q) || (term.label ?? '').toLowerCase().includes(q);
}

/** The tree pruned to the nodes that match `query` and their ancestors. */
export function filterTree(roots: TreeNode[], query: string): TreeNode[] {
  if (!query.trim()) return roots;
  const keep = (n: TreeNode): TreeNode | null => {
    const kids = n.children.map(keep).filter((k): k is TreeNode => k !== null);
    if (kids.length > 0 || (!n.external && matches(n, query))) return { ...n, children: kids };
    return null;
  };
  return roots.map(keep).filter((n): n is TreeNode => n !== null);
}

/** Every key of the tree, for "expand all". */
export function allKeys(roots: TreeNode[]): string[] {
  const out: string[] = [];
  const walk = (n: TreeNode) => {
    out.push(n.key);
    n.children.forEach(walk);
  };
  roots.forEach(walk);
  return out;
}

/** The keys open at first: everything in a small vocabulary, nothing in a large one. */
export function initialExpanded(roots: TreeNode[], classCount: number): Set<string> {
  return new Set(classCount <= LARGE_VOCABULARY ? allKeys(roots) : []);
}

/** A tree row to render: a node with its depth and whether it is open. */
export interface TreeRow {
  node: TreeNode;
  depth: number;
  open: boolean;
}

/** The visible rows of `roots` with `expanded` keys open (all open when `everything`). */
export function visibleRows(roots: TreeNode[], expanded: Set<string>, everything = false): TreeRow[] {
  const out: TreeRow[] = [];
  const walk = (n: TreeNode, depth: number) => {
    const open = n.children.length > 0 && (everything || expanded.has(n.key));
    out.push({ node: n, depth, open });
    if (open) n.children.forEach((c) => walk(c, depth + 1));
  };
  roots.forEach((r) => walk(r, 0));
  return out;
}

/** The keys to open so that the first node of `iri` is visible. */
export function revealKeys(roots: TreeNode[], iri: string): string[] {
  const path: string[] = [];
  const find = (n: TreeNode, trail: string[]): boolean => {
    if (n.iri === iri && !n.external) {
      path.push(...trail);
      return true;
    }
    return n.children.some((c) => find(c, [...trail, n.key]));
  };
  roots.some((r) => find(r, []));
  return path;
}

/** A link on a card: an IRI and the name to show. */
export interface Ref {
  iri: string;
  name: string;
  /** Not declared in this vocabulary. */
  external: boolean;
}

export interface PropertyRef extends Ref {
  range: Ref[];
}

/** The card of a selected class or property. */
export interface Card {
  kind: 'class' | 'property' | 'external';
  iri: string;
  name: string;
  label: string | null;
  comment: string | null;
  parents: Ref[];
  children: Ref[];
  /** For a class: the properties whose domain is the class. */
  properties: PropertyRef[];
  /** For a property. */
  domain: Ref[];
  range: Ref[];
  /** Pages of the vault annotated with the class. */
  pages: string[];
}

/** Look up names of the vocabulary's IRIs. */
export function namer(data: Pick<OntologyData, 'classes' | 'properties' | 'external'>): (iri: string) => Ref {
  const names = new Map<string, Ref>();
  for (const e of data.external) names.set(e.iri, { iri: e.iri, name: e.name, external: true });
  for (const t of [...data.classes, ...data.properties]) names.set(t.iri, { iri: t.iri, name: t.name, external: false });
  return (iri) => names.get(iri) ?? { iri, name: iri, external: true };
}

/** The card of `iri`, or null when the vocabulary does not know it. */
export function cardOf(data: OntologyData, iri: string, usage: Usage = {}): Card | null {
  const ref = namer(data);
  const cls = data.classes.find((c) => c.iri === iri);
  const prop = cls ? undefined : data.properties.find((p) => p.iri === iri);
  const ext = cls || prop ? undefined : data.external.find((e) => e.iri === iri);
  const term = cls ?? prop;
  if (!term && !ext) return null;
  const sorted = (refs: Ref[]) => refs.sort(byName);
  const subclasses = data.classes.filter((c) => c.parents.includes(iri)).map((c) => ref(c.iri));
  const subproperties = data.properties.filter((p) => p.parents.includes(iri)).map((p) => ref(p.iri));
  return {
    kind: cls ? 'class' : prop ? 'property' : 'external',
    iri,
    name: term?.name ?? ext!.name,
    label: term?.label ?? null,
    comment: term?.comment ?? null,
    parents: sorted((term?.parents ?? []).map(ref)),
    children: sorted(prop ? subproperties : subclasses),
    properties: cls || ext
      ? data.properties
          .filter((p) => (p.domain ?? []).includes(iri))
          .map((p) => ({ ...ref(p.iri), range: (p.range ?? []).map(ref) }))
          .sort(byName)
      : [],
    domain: sorted((prop?.domain ?? []).map(ref)),
    range: sorted((prop?.range ?? []).map(ref)),
    pages: usage[iri] ?? [],
  };
}

/** `name` without the vocabulary's own prefix: `my:Recipe` → `Recipe`. */
export function shortName(name: string, prefix: string | null): string {
  return prefix && name.startsWith(`${prefix}:`) ? name.slice(prefix.length + 1) : name;
}

export interface SchemaNode {
  id: string;
  label: string;
  external: boolean;
}

export interface SchemaEdge {
  id: string;
  source: string;
  target: string;
  kind: 'subclass' | 'property';
  label: string;
}

export interface Schema {
  nodes: SchemaNode[];
  edges: SchemaEdge[];
  /** Whether only a neighbourhood is shown. */
  partial: boolean;
}

const DATATYPE_NAMESPACES = ['http://www.w3.org/2001/XMLSchema#', 'http://www.w3.org/2000/01/rdf-schema#Literal'];

function isDatatype(iri: string): boolean {
  return DATATYPE_NAMESPACES.some((ns) => iri.startsWith(ns));
}

/** Every edge of the vocabulary: subclass (child → parent) and property (domain → range). */
export function schemaEdges(data: Pick<OntologyData, 'classes' | 'properties' | 'prefix'>): SchemaEdge[] {
  const edges: SchemaEdge[] = [];
  for (const c of data.classes) {
    for (const p of c.parents) {
      if (p !== c.iri) edges.push({ id: `sub:${c.iri}>${p}`, source: c.iri, target: p, kind: 'subclass', label: '' });
    }
  }
  for (const p of data.properties) {
    if (p.kind === 'datatype' || p.kind === 'annotation') continue;
    for (const d of p.domain ?? []) {
      for (const r of p.range ?? []) {
        if (isDatatype(r)) continue;
        edges.push({ id: `prop:${p.iri}:${d}>${r}`, source: d, target: r, kind: 'property', label: shortName(p.name, data.prefix) });
      }
    }
  }
  return edges;
}

/** The class of the most edges: where a large schema starts when nothing is selected. */
export function busiestClass(data: OntologyData): string | null {
  const degree = new Map<string, number>();
  for (const e of schemaEdges(data)) {
    degree.set(e.source, (degree.get(e.source) ?? 0) + 1);
    degree.set(e.target, (degree.get(e.target) ?? 0) + 1);
  }
  let best: string | null = null;
  for (const c of data.classes) {
    if (best === null || (degree.get(c.iri) ?? 0) > (degree.get(best) ?? 0)) best = c.iri;
  }
  return best;
}

/**
 * The nodes and edges of the schema: everything, or for a vocabulary of more
 * than {@link LARGE_VOCABULARY} classes (unless `all`) the classes within two
 * steps of `focus`.
 */
export function schemaOf(data: OntologyData, focus: string | null, all: boolean): Schema {
  const edges = schemaEdges(data);
  const ref = namer(data);
  const partial = !all && data.classes.length > LARGE_VOCABULARY;
  let keep: Set<string> | null = null;
  if (partial) {
    const start = focus && (data.classes.some((c) => c.iri === focus) || data.external.some((e) => e.iri === focus)) ? focus : busiestClass(data);
    keep = new Set(start ? [start] : []);
    let frontier = [...keep];
    for (let step = 0; step < 2; step++) {
      const next: string[] = [];
      for (const e of edges) {
        for (const [a, b] of [[e.source, e.target], [e.target, e.source]]) {
          if (frontier.includes(a) && !keep.has(b)) {
            keep.add(b);
            next.push(b);
          }
        }
      }
      frontier = next;
    }
  }
  const shown = edges.filter((e) => !keep || (keep.has(e.source) && keep.has(e.target)));
  const ids = new Set<string>();
  for (const c of data.classes) if (!keep || keep.has(c.iri)) ids.add(c.iri);
  for (const e of shown) {
    ids.add(e.source);
    ids.add(e.target);
  }
  const nodes = [...ids].map((id) => {
    const r = ref(id);
    return { id, label: shortName(r.name, data.prefix), external: r.external };
  });
  return { nodes, edges: shown, partial };
}
