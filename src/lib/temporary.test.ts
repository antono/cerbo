import { describe, expect, it } from 'vitest';
import {
  isTemporaryChangedEvent,
  objectsWithTemporary,
  pagesWithTemporary,
  temporaryKind,
  TEMPORARY_TEXT,
  unsavedCount,
  withoutTemporary,
  type TemporaryObject,
  type UnsavedTemporary,
} from './temporary';

const report: TemporaryObject = { uuid: 'r', title: 'Q4 report', objectType: 'Note', virtualPath: null };
const costs: TemporaryObject = { uuid: 'c', title: 'Costs', objectType: 'Database', virtualPath: 'money' };

describe('temporary objects in the lookup lists', () => {
  it('adds temporary notes to the pages and every temporary object to the objects', () => {
    const pages = [{ uuid: 'p', title: 'Notes', virtualPath: null }];
    expect(pagesWithTemporary(pages, [report, costs]).map((p) => p.uuid)).toEqual(['p', 'r']);
    const objects = [{ uuid: 'p', title: 'Notes', objectType: 'Note' }];
    expect(objectsWithTemporary(objects, [report, costs])).toEqual([
      { uuid: 'p', title: 'Notes', objectType: 'Note' },
      { uuid: 'r', title: 'Q4 report', objectType: 'Note' },
      { uuid: 'c', title: 'Costs', objectType: 'Database' },
    ]);
  });

  it('lists a saved object once: the vault has it now', () => {
    const pages = [{ uuid: 'r', title: 'Q4 report', virtualPath: null }];
    expect(pagesWithTemporary(pages, [report])).toHaveLength(1);
    expect(objectsWithTemporary([{ uuid: 'r', title: 'Q4 report', objectType: 'Note' }], [report])).toHaveLength(1);
  });

  it('takes temporary objects out of what search offers', () => {
    const pages = [{ uuid: 'p' }, { uuid: 'r' }];
    expect(withoutTemporary(pages, [report])).toEqual([{ uuid: 'p' }]);
    expect(withoutTemporary(pages, [])).toEqual(pages);
  });
});

describe('the temporary_changed event', () => {
  it('is recognised with each change', () => {
    for (const change of ['created', 'changed', 'saved', 'removed']) {
      expect(isTemporaryChangedEvent({ kind: 'temporary_changed', vault: 'v', object: 'o', change })).toBe(true);
    }
  });

  it('is not another event or a change it does not know', () => {
    expect(isTemporaryChangedEvent({ kind: 'page_changed', vault: 'v', page: 'o' })).toBe(false);
    expect(isTemporaryChangedEvent({ kind: 'temporary_changed', vault: 'v', object: 'o', change: 'renamed' })).toBe(false);
    expect(isTemporaryChangedEvent(null)).toBe(false);
  });
});

describe('texts', () => {
  it('names the kind of the open object', () => {
    expect(temporaryKind('Note')).toBe('note');
    expect(temporaryKind('Database')).toBe('database');
    expect(temporaryKind('Canvas')).toBe('canvas');
    expect(TEMPORARY_TEXT.bar(temporaryKind('Database'))).toBe('Temporary database');
  });

  it('counts what the quit dialog will delete', () => {
    const row = (saved: boolean): UnsavedTemporary => ({ ...report, vaultId: 'v', vaultName: null, saved, error: null });
    expect(unsavedCount([row(false), row(true), row(false)])).toBe(2);
    expect(TEMPORARY_TEXT.quitNote(1)).toContain('One temporary object');
    expect(TEMPORARY_TEXT.quitNote(137)).toContain('137 temporary objects');
  });
});
