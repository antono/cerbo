import { describe, expect, it } from 'vitest';
import { flattenVisible } from './page-tree';
import {
  appendObject,
  appendPage,
  buildViewTree,
  canMoveAt,
  dropViewNode,
  dropViewNodeAtRoot,
  hasRootObject,
  hasRootPage,
  moveAt,
  removeAt,
  addableViews,
  defaultView,
  viewDropZone,
  viewIdToShow,
  type ResolvedNode,
  type StoredNode,
  type ViewMeta,
} from './view-tree';

const page = (uuid: string, title = uuid): ResolvedNode => ({ kind: 'page', uuid, title, missing: false });

describe('buildViewTree', () => {
  const nodes: ResolvedNode[] = [
    { kind: 'folder', name: 'Cities', children: [page('a', 'Berlin'), page('b', 'Rome')] },
    page('a', 'Berlin'),
    { kind: 'page', uuid: 'gone', title: '', missing: true },
    { kind: 'query', name: 'Open', children: [page('c', 'Found')], total: 3, error: null },
    { kind: 'query', name: 'Broken', children: [], total: 0, error: 'boom' },
  ];
  const tree = buildViewTree(nodes);

  it('keeps the stored order and gives every folder a unique made-up path', () => {
    expect(tree.map((n) => (n.kind === 'folder' ? n.path : n.uuid))).toEqual(['~0', 'a', 'gone', '~3', '~4']);
  });

  it('lets the same page stand in two places with distinct row keys', () => {
    const rows = flattenVisible(tree, new Set());
    const keys = rows.filter((r) => r.kind === 'page' && r.uuid === 'a').map((r) => (r.kind === 'page' ? r.key : ''));
    expect(keys).toHaveLength(2);
    expect(new Set(keys).size).toBe(2);
  });

  it('marks a missing page and shows the query note', () => {
    const missing = tree[2];
    expect(missing).toMatchObject({ kind: 'page', title: 'Missing page', missing: true });
    expect(tree[3]).toMatchObject({ kind: 'folder', variant: 'query', info: '1 of 3', pageCount: 1 });
    expect(tree[4]).toMatchObject({ variant: 'query', info: 'error: boom' });
  });

  it('records where stored nodes sit, and none for pages a query found', () => {
    const cities = tree[0];
    expect(cities.kind === 'folder' && cities.children[1]).toMatchObject({ uuid: 'b', nodePath: [0, 1] });
    const open = tree[3];
    expect(open.kind === 'folder' && open.children[0]).toMatchObject({ uuid: 'c', nodePath: null });
    expect(open.kind === 'folder' && open.nodePath).toEqual([3]);
  });

  it('does not show the pages of a collapsed folder', () => {
    const rows = flattenVisible(tree, new Set(['~0']));
    expect(rows.some((r) => r.kind === 'page' && r.uuid === 'b')).toBe(false);
  });
});

describe('editing stored nodes', () => {
  const nodes: StoredNode[] = [
    { kind: 'folder', name: 'F', children: [{ kind: 'object', uuid: 'a' }, { kind: 'object', uuid: 'b' }] },
    { kind: 'object', uuid: 'c' },
  ];

  it('removes a nested node without touching the original', () => {
    const next = removeAt(nodes, [0, 0]);
    expect(next[0]).toEqual({ kind: 'folder', name: 'F', children: [{ kind: 'object', uuid: 'b' }] });
    expect(nodes[0]).toMatchObject({ children: [{ uuid: 'a' }, { uuid: 'b' }] });
  });

  it('moves among siblings and stops at either end', () => {
    expect(moveAt(nodes, [0, 0], 1)[0]).toMatchObject({ children: [{ uuid: 'b' }, { uuid: 'a' }] });
    expect(moveAt(nodes, [1], -1).map((n) => n.kind)).toEqual(['object', 'folder']);
    expect(canMoveAt(nodes, [0, 0], -1)).toBe(false);
    expect(canMoveAt(nodes, [1], 1)).toBe(false);
    expect(moveAt(nodes, [1], 1)).toBe(nodes);
  });

  it('ignores a path that names nothing', () => {
    expect(removeAt(nodes, [5])).toBe(nodes);
    expect(removeAt(nodes, [1, 0])).toBe(nodes);
  });

  it('appends an object reference at the root', () => {
    const next = appendObject(nodes, 'z');
    expect(next.at(-1)).toEqual({ kind: 'object', uuid: 'z' });
    expect(hasRootObject(next, 'z')).toBe(true);
    expect(hasRootObject(nodes, 'a')).toBe(false);
    expect(appendPage(nodes, 'z')).toEqual(next);
    expect(hasRootPage(next, 'z')).toBe(true);
  });
});

describe('dropping stored nodes in a view', () => {
  const nodes: StoredNode[] = [
    { kind: 'folder', name: 'F', children: [{ kind: 'object', uuid: 'a' }, { kind: 'object', uuid: 'b' }] },
    { kind: 'object', uuid: 'c' },
    { kind: 'object', uuid: 'd' },
  ];
  const uuids = (n: StoredNode[]): string[] => n.map((x) => (x.kind === 'folder' ? `F:${x.children?.map((c) => (c.kind === 'object' ? c.uuid : c.kind)).join(',')}` : x.kind === 'object' ? x.uuid : x.kind));

  it('moves a root object before or after another and puts it last at the root', () => {
    expect(uuids(dropViewNode(nodes, [2], [1], 'before')!)).toEqual(['F:a,b', 'd', 'c']);
    expect(uuids(dropViewNode(nodes, [1], [2], 'after')!)).toEqual(['F:a,b', 'd', 'c']);
    expect(uuids(dropViewNodeAtRoot(nodes, [0, 0])!)).toEqual(['F:b', 'c', 'd', 'a']);
    expect(dropViewNodeAtRoot(nodes, [2])).toBeNull();
  });

  it('moves an object into a folder and out of one, keeping order', () => {
    expect(dropViewNode(nodes, [1], [0], 'inside-last')![0]).toEqual({
      kind: 'folder',
      name: 'F',
      children: [{ kind: 'object', uuid: 'a' }, { kind: 'object', uuid: 'b' }, { kind: 'object', uuid: 'c' }],
    });
    expect(dropViewNode(nodes, [0, 1], [0], 'inside-first')![0]).toMatchObject({
      children: [{ kind: 'object', uuid: 'b' }, { kind: 'object', uuid: 'a' }],
    });
    expect(uuids(dropViewNode(nodes, [0, 1], [1], 'before')!)).toEqual(['F:a', 'b', 'c', 'd']);
  });

  it('moves a folder with its children and refuses putting it inside itself', () => {
    expect(uuids(dropViewNode(nodes, [0], [2], 'after')!)).toEqual(['c', 'd', 'F:a,b']);
    expect(dropViewNode(nodes, [0], [0], 'inside-last')).toBeNull();
    expect(dropViewNode(nodes, [0], [0, 0], 'before')).toBeNull();
    expect(dropViewNode(nodes, [0], [1], 'inside-last')).toBeNull();
  });

  it('ignores drops that change nothing', () => {
    expect(dropViewNode(nodes, [1], [1], 'before')).toBeNull();
    expect(dropViewNode(nodes, [1], [1], 'after')).toBeNull();
    expect(dropViewNode(nodes, [1], [2], 'before')).toBeNull();
    expect(dropViewNode(nodes, [0, 0], [0, 1], 'before')).toBeNull();
  });

  it('gives query rows before/after zones only', () => {
    const query = { kind: 'folder' as const, path: '~1', name: 'Q', depth: 0, expanded: true, pinned: false, pageCount: 0, objectCount: 0, hasChildren: true, variant: 'query' as const, info: undefined, nodePath: [1] };
    expect(viewDropZone(query, 0, 20, 2)).toBe('before');
    expect(viewDropZone(query, 0, 20, 18)).toBe('after');
  });
});

describe('the default view (spec `vault-tree-view`)', () => {
  const ALL = 'b3f0b1c2-0d4e-5a6b-8c7d-000000000137';
  const views: ViewMeta[] = [
    { uuid: ALL, title: 'All notes', default: true },
    { uuid: 'trip', title: 'Berlin trip' },
  ];

  it('is found by its flag', () => {
    expect(defaultView(views)?.uuid).toBe(ALL);
    expect(defaultView([{ uuid: 'trip', title: 'Berlin trip' }])).toBeUndefined();
  });

  it('shows as the folder tree for its own uuid, in any case, and for no choice', () => {
    expect(viewIdToShow(ALL, views)).toBeNull();
    expect(viewIdToShow(ALL.toUpperCase(), views)).toBeNull();
    expect(viewIdToShow(null, views)).toBeNull();
    expect(viewIdToShow(undefined, views)).toBeNull();
    expect(viewIdToShow('', views)).toBeNull();
  });

  it('leaves another view, and an unknown id, as they are', () => {
    expect(viewIdToShow('trip', views)).toBe('trip');
    expect(viewIdToShow('gone', views)).toBe('gone');
  });

  it('is never a target of "Add to view"', () => {
    expect(addableViews(views, null).map((v) => v.uuid)).toEqual(['trip']);
    expect(addableViews(views, 'trip')).toEqual([]);
  });
});
