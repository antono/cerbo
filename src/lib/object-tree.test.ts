import { describe, expect, it, vi } from 'vitest';
import { buildPageTree, flattenVisible, steppableUuids, visiblePageUuids, type TreePage, type TreeRow } from './page-tree';
import { objectRowMenu } from './tree-menu';
import { rowIcon, rowTypeLabel, typeFilterLabel } from './object-icons';
import { BookA, Database, FileImage, FileText, Paperclip } from 'lucide-svelte';

// Spec `object-tree`: every object but views in the "All notes" tree, the
// type filter, and the folder rules under it.

const entries: TreePage[] = [
  { uuid: 'p1', title: 'Home', virtualPath: null, objectType: 'Note', hasPage: true },
  { uuid: 'o1', title: 'Vocab', virtualPath: null, objectType: 'Ontology', hasPage: true },
  { uuid: 'd1', title: 'Library', virtualPath: 'data', objectType: 'Database', hasPage: false },
  { uuid: 'a1', title: 'map.png', virtualPath: 'img', objectType: 'Attachment', hasPage: false },
  { uuid: 'p2', title: 'Trip', virtualPath: 'img', objectType: 'Note', hasPage: true },
  { uuid: 'a2', title: 'scan.pdf', virtualPath: 'scans', objectType: 'Attachment', hasPage: false },
];

const labels = (rows: TreeRow[]) =>
  rows.map((r) => (r.kind === 'folder' ? `${r.path}/` : `${r.title}${r.objectType ? ` [${r.objectType}]` : ''}`));

describe('the object tree', () => {
  it('lists every type at its virtual path, objects without a page marked', () => {
    const rows = flattenVisible(buildPageTree(entries), new Set());
    expect(labels(rows)).toEqual([
      'data/',
      'Library [Database]',
      'img/',
      'map.png [Attachment]',
      'Trip',
      'scans/',
      'scan.pdf [Attachment]',
      'Home',
      'Vocab [Ontology]',
    ]);
    const library = rows.find((r) => r.kind === 'page' && r.uuid === 'd1');
    expect(library).toMatchObject({ noPage: true, objectType: 'Database' });
    const vocab = rows.find((r) => r.kind === 'page' && r.uuid === 'o1');
    expect(vocab && 'noPage' in vocab).toBe(false);
  });

  it('hides filtered types, and folders holding only hidden rows', () => {
    const rows = flattenVisible(buildPageTree(entries, undefined, new Set(['Attachment'])), new Set());
    expect(labels(rows)).toEqual(['data/', 'Library [Database]', 'img/', 'Trip', 'Home', 'Vocab [Ontology]']);
  });

  it('keeps a pinned folder whose objects are all hidden', () => {
    const tree = buildPageTree(entries, { pinned: ['scans'], order: {} }, new Set(['Attachment']));
    const scans = tree.find((n) => n.kind === 'folder' && n.path === 'scans');
    expect(scans).toMatchObject({ pageCount: 0, objectCount: 1, children: [] });
  });

  it('counts hidden objects for Delete folder, shown rows for the badge', () => {
    const tree = buildPageTree(entries, undefined, new Set(['Attachment']));
    const img = tree.find((n) => n.kind === 'folder' && n.path === 'img');
    expect(img).toMatchObject({ pageCount: 1, objectCount: 2 });
  });

  it('steps through pages only with next and previous', () => {
    const rows = flattenVisible(buildPageTree(entries), new Set());
    expect(visiblePageUuids(rows)).toEqual(['p2', 'p1', 'o1']);
  });

  it('steps J / K through every object that opens in Cerbo, in tree order', () => {
    const rows = flattenVisible(buildPageTree(entries), new Set());
    // The database and the picture have viewers; the PDF here would go to another app.
    const inside = new Set(['d1', 'a1']);
    expect(steppableUuids(rows, (uuid) => inside.has(uuid))).toEqual(['d1', 'a1', 'p2', 'p1', 'o1']);
  });

  it('never steps onto a missing object', () => {
    const rows = flattenVisible(buildPageTree(entries), new Set()).map((r) =>
      r.kind === 'page' && r.uuid === 'p2' ? { ...r, missing: true } : r,
    );
    expect(steppableUuids(rows, () => true)).toEqual(['d1', 'a1', 'a2', 'p1', 'o1']);
  });
});

describe('object row menu', () => {
  const actions = { open: vi.fn(), move: vi.fn(), rename: vi.fn(), remove: vi.fn() };
  const addToView = [{ label: 'Add to view: Reading', onSelect: vi.fn() }];

  it('offers Open, Move to…, Rename, Add to view and Delete for any object', () => {
    const items = objectRowMenu({ noPage: true }, actions, [], addToView);
    expect(items.map((i) => i.label)).toEqual(['Open', 'Move to…', 'Rename', 'Add to view: Reading', 'Delete']);
    expect(items.at(-1)?.danger).toBe(true);
  });

  it('offers Copy link and keeps the row order entries', () => {
    const copyLink = vi.fn();
    const items = objectRowMenu(
      { noPage: true },
      { ...actions, copyLink },
      [{ label: 'Move up', onSelect: vi.fn() }],
      addToView,
    );
    expect(items.map((i) => i.label)).toEqual(['Open', 'Move to…', 'Rename', 'Copy link', 'Move up', 'Add to view: Reading', 'Delete']);
    items.find((i) => i.id === 'row.copy-link')!.onSelect();
    expect(copyLink).toHaveBeenCalled();
  });

  it('runs the row action', () => {
    objectRowMenu({ noPage: true }, actions).find((i) => i.id === 'row.rename')!.onSelect();
    expect(actions.rename).toHaveBeenCalled();
  });

  it('offers Add to chat context after Open where there is an Agent panel', () => {
    const addToChat = vi.fn();
    const items = objectRowMenu({ noPage: true }, { ...actions, addToChat });
    expect(items.map((i) => i.label)).toEqual(['Open', 'Add to chat context', 'Move to…', 'Rename', 'Delete']);
    items.find((i) => i.id === 'row.add-to-chat')!.onSelect();
    expect(addToChat).toHaveBeenCalled();
  });
});

describe('row icons and type names', () => {
  it('draws each type with its own icon', () => {
    expect(rowIcon({ uuid: 'p', title: 'Home' })).toBe(FileText);
    expect(rowIcon({ uuid: 'o', title: 'Vocab', objectType: 'Ontology' })).toBe(BookA);
    expect(rowIcon({ uuid: 'd', title: 'Library', objectType: 'Database' })).toBe(Database);
    expect(rowIcon({ uuid: 'a', title: 'map.png', objectType: 'Attachment' })).toBe(FileImage);
    expect(rowIcon({ uuid: 'a', title: 'notes.zip', objectType: 'Attachment' })).toBe(Paperclip);
  });

  it('names the type for assistive technology', () => {
    expect(rowTypeLabel({ uuid: 'a', title: 'map.png', objectType: 'Attachment' })).toBe('Image');
    expect(rowTypeLabel({ uuid: 'd', title: 'Library', objectType: 'Database' })).toBe('Database');
    expect(rowTypeLabel({ uuid: 'p', title: 'Home' })).toBe('Note');
  });

  it('names filter entries in the plural', () => {
    expect(['Note', 'Attachment', 'Ontology'].map(typeFilterLabel)).toEqual(['Notes', 'Attachments', 'Ontologies']);
  });
});
