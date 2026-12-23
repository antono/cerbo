import { beforeAll, describe, expect, it } from 'vitest';
import { setObjectTypes } from './object-types';
import {
  canDiscard,
  canPreview,
  canViewDiff,
  changesText,
  deletedTime,
  discardPlan,
  emptyTrashText,
  kindLabel,
  kindType,
  mayHaveMore,
  nextLimit,
  restorable,
  trashCountText,
  trashKey,
} from './vault-history';

beforeAll(() => {
  setObjectTypes([
    { type: 'Note', label: 'Note', plural: 'Notes', diffable: true },
    { type: 'Database', label: 'Database', plural: 'Databases', diffable: true },
    { type: 'Attachment', label: 'Attachment', plural: 'Attachments', diffable: false },
  ]);
});

const object = (kind: string, ...changes: string[]) => ({ uuid: 'u', kind, title: 'T', changes });

describe('kinds', () => {
  it('reads a page as a note and other kinds by name', () => {
    expect(kindType('page')).toBe('Note');
    expect(kindType('database')).toBe('Database');
    expect(kindType(undefined)).toBe('Note');
    expect(kindLabel('attachment')).toBe('Attachment');
  });
});

describe('uncommitted rows', () => {
  it('names the changes', () => {
    expect(changesText(object('page', 'edited', 'renamed'))).toBe('edited, renamed');
    expect(changesText({})).toBe('changed');
  });

  it('offers View diff for a changed text of a diffable type', () => {
    expect(canViewDiff(object('page', 'edited'))).toBe(true);
    expect(canViewDiff(object('database', 'created'))).toBe(true);
    expect(canViewDiff(object('page', 'renamed'))).toBe(false);
    expect(canViewDiff(object('page', 'edited', 'deleted'))).toBe(false);
    expect(canViewDiff(object('attachment', 'created'))).toBe(false);
  });

  it('offers Preview in a commit by the same rule, also for what was later deleted', () => {
    expect(canPreview(object('page', 'edited'))).toBe(true);
    expect(canPreview(object('page', 'trashed'))).toBe(false);
    expect(canPreview(object('attachment', 'edited'))).toBe(false);
  });

  it('offers Discard for all but a new object already in the trash', () => {
    expect(canDiscard(object('page', 'edited'))).toBe(true);
    expect(canDiscard(object('page', 'created'))).toBe(true);
    expect(canDiscard(object('page', 'trashed'))).toBe(true);
    expect(canDiscard(object('page', 'created', 'trashed'))).toBe(false);
  });

  it('says what a discard does', () => {
    expect(discardPlan(object('page', 'edited')).text).toContain('uncommitted changes will be lost');
    expect(discardPlan(object('page', 'edited')).button).toBe('Discard changes');
    expect(discardPlan(object('database', 'created')).text).toContain('This database was created after the last commit');
    expect(discardPlan(object('page', 'created')).button).toBe('Move to trash');
    expect(discardPlan(object('page', 'trashed')).button).toBe('Bring back');
    expect(discardPlan(object('page', 'deleted')).text).toContain('come back');
    expect(discardPlan(object('page', 'restored')).text).toContain('moved back there');
  });
});

describe('trash', () => {
  it('counts in words', () => {
    expect(trashCountText(0)).toBe('Trash is empty');
    expect(trashCountText(1)).toBe('Trash: 1 object');
    expect(trashCountText(137)).toBe('Trash: 137 objects');
  });

  it('reads the deletion time of an entry', () => {
    expect(deletedTime('20261223T101500.123456Z')).toBe(Date.UTC(2026, 11, 23, 10, 15, 0) / 1000);
    expect(deletedTime('nonsense')).toBeNull();
  });

  it('offers Restore on the newest copy of each object only', () => {
    const entries = [
      { uuid: 'a', title: 'A', deleted: '20261223T100000.000000Z', entry: '20261223T100000.000000Z-a' },
      { uuid: 'b', title: 'B', deleted: '20261222T100000.000000Z', entry: '20261222T100000.000000Z-b' },
      { uuid: 'a', title: 'A', deleted: '20261221T100000.000000Z', entry: '20261221T100000.000000Z-a' },
    ];
    expect([...restorable(entries)]).toEqual(['20261223T100000.000000Z-a', '20261222T100000.000000Z-b']);
    expect(trashKey({ uuid: 'c', title: 'C', deleted: 'x' })).toBe('x-c');
  });

  it('says what emptying does, with the history in a git-backed vault', () => {
    expect(emptyTrashText(1, false)).toBe('1 object will be removed from the trash for good. This cannot be undone from Cerbo.');
    expect(emptyTrashText(137, true)).toContain('137 objects');
    expect(emptyTrashText(137, true)).toContain("stay in the vault's history");
  });
});

describe('paging', () => {
  it('asks for 50 more, up to 1000', () => {
    expect(nextLimit(50)).toBe(100);
    expect(nextLimit(990)).toBe(1000);
    expect(mayHaveMore(50, 50)).toBe(true);
    expect(mayHaveMore(37, 50)).toBe(false);
    expect(mayHaveMore(1000, 1000)).toBe(false);
  });
});
