import { describe, expect, it } from 'vitest';
import { openState, type OpenSources } from './open-state';

const base: OpenSources = {
  currentUuid: 'p1',
  viewer: null,
  pages: [{ uuid: 'p1', title: 'Index' }],
  objects: [
    { uuid: 'p1', title: 'Index', objectType: 'Note' },
    { uuid: 'd1', title: 'Books', objectType: 'Database' },
  ],
  views: [
    { uuid: 'all', title: 'All notes', default: true },
    { uuid: 'w', title: 'Work' },
  ],
  activeViewId: null,
};

describe('openState', () => {
  it('names the open page and the default view', () => {
    expect(openState(base)).toEqual({
      object: { uuid: 'p1', title: 'Index', objectType: 'Note' },
      view: { uuid: 'all', title: 'All notes', objectType: 'View' },
    });
  });

  it('names the object a viewer shows and the active view', () => {
    const open = openState({ ...base, viewer: { uuid: 'd1' }, activeViewId: 'w' });
    expect(open.object).toEqual({ uuid: 'd1', title: 'Books', objectType: 'Database' });
    expect(open.view?.title).toBe('Work');
  });

  it('says that the open object is temporary', () => {
    expect(openState({ ...base, temporary: [{ uuid: 'p1' }] }).object).toEqual({
      uuid: 'p1',
      title: 'Index',
      objectType: 'Note',
      temporary: true,
    });
    expect(openState({ ...base, temporary: [{ uuid: 'other' }] }).object?.temporary).toBeUndefined();
  });

  it('has no object when nothing (known) is open', () => {
    expect(openState({ ...base, currentUuid: null }).object).toBeUndefined();
    expect(openState({ ...base, currentUuid: 'gone' }).object).toBeUndefined();
  });
});
