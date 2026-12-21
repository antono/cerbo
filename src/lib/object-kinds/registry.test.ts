import { describe, expect, it, vi } from 'vitest';
import { typeLabel } from '../object-types';
import { FilePlus } from 'lucide-svelte';
import { builtinKinds, kindActionId, kindById, kindForObjectType, kinds, kindsInTree, newKindLabel, sortKinds, type ObjectKind } from './registry.js';
import { newMenuItems } from './menu';

function kind(id: string, order: number, inTree = true, create = vi.fn(async () => {})): ObjectKind {
  return { id, label: id[0].toUpperCase() + id.slice(1), icon: FilePlus, order, inTree, create };
}

describe('object kinds registry', () => {
  it('finds page, view, database, canvas and folder, in that order', () => {
    expect(kinds().map((k) => k.id)).toEqual(['page', 'view', 'database', 'canvas', 'folder']);
  });

  it('leaves views out of the kinds made in a folder', () => {
    expect(kindsInTree().map((k) => k.id)).toEqual(['page', 'database', 'canvas', 'folder']);
  });

  it('orders by `order`, then id', () => {
    const list = sortKinds([kind('b', 20), kind('a', 20), kind('c', 10)]);
    expect(list.map((k) => k.id)).toEqual(['c', 'a', 'b']);
  });

  it('keeps the older command ids for page and folder', () => {
    expect(kinds().map(kindActionId)).toEqual(['page.new', 'object.new.view', 'object.new.database', 'object.new.canvas', 'folder.new']);
  });

  it('looks kinds up by id', () => {
    expect(kindById('view')?.label).toBe('View');
    expect(kindById('database')?.label).toBe('Database');
    expect(kindById('canvas')?.label).toBe('Canvas');
    expect(kindById('spreadsheet')).toBeNull();
  });

  it('names commands "New <kind>"', () => {
    expect(kinds().map(newKindLabel)).toEqual(['New note', 'New view', 'New database', 'New canvas', 'New folder']);
  });

  it('leaves a kind without create out of menus, but knows its object type', () => {
    expect(builtinKinds.some((k) => k.id === 'ontology')).toBe(true);
    expect(kinds().some((k) => k.id === 'ontology')).toBe(false);
    expect(kindsInTree().some((k) => k.id === 'ontology')).toBe(false);
    expect(kindForObjectType('Ontology')?.rightPanels).toEqual(['links', 'agent', 'history']);
  });
});

describe('kind labels', () => {
  it('a kind that makes an object type takes its label from the type table', () => {
    for (const kind of kinds().filter((k) => k.objectType)) {
      expect(kind.label).toBe(typeLabel(kind.objectType!));
    }
  });
});

describe('newMenuItems', () => {
  it('labels entries for the New menu, the Add menu and a folder row', () => {
    const onError = vi.fn();
    expect(newMenuItems(kinds(), { onError }).map((i) => i.label)).toEqual(['Note', 'View', 'Database', 'Canvas', 'Folder']);
    expect(newMenuItems(kinds(), { labels: 'new', onError }).map((i) => i.label)).toEqual([
      'New note',
      'New view',
      'New database',
      'New canvas',
      'New folder',
    ]);
    expect(newMenuItems(kindsInTree(), { labels: 'here', onError }).map((i) => i.label)).toEqual([
      'New note here',
      'New database here',
      'New canvas here',
      'New folder here',
    ]);
  });

  it('shows Ctrl+N on the page entry only', () => {
    const hints = newMenuItems(kinds(), { onError: vi.fn() }).map((i) => i.hint);
    expect(hints[0]).toMatch(/^(Ctrl|⌘)\+N$/);
    expect(hints.slice(1)).toEqual([undefined, undefined, undefined, undefined]);
  });

  it('creates the kind in the folder the menu belongs to', () => {
    const page = kind('page', 10);
    newMenuItems([page], { path: 'projects/2026', onError: vi.fn() })[0].onSelect();
    expect(page.create).toHaveBeenCalledWith({ path: 'projects/2026' });
  });

  it('reports a failed creation', async () => {
    const broken = kind('broken', 10, true, vi.fn(async () => {
      throw new Error('disk full');
    }));
    const onError = vi.fn();
    newMenuItems([broken], { onError })[0].onSelect();
    await vi.waitFor(() => expect(onError).toHaveBeenCalledWith('Error: disk full'));
  });
});
