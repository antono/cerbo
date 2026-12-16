import { describe, expect, it } from 'vitest';
import { panelSubjectOf } from './panel-subject';
import { ALL_RIGHT_PANELS, DEFAULT_OBJECT_PANELS } from './right-panels';

const pages = [{ uuid: 'p1', title: 'Reading' }];
const objects = [
  { uuid: 'db1', title: 'Books', objectType: 'Database' },
  { uuid: 'a1', title: 'cover.png', objectType: 'Attachment' },
];

describe('panelSubjectOf', () => {
  it('is null with nothing open', () => {
    expect(panelSubjectOf({ viewer: null, currentUuid: null, pages, objects })).toBeNull();
  });

  it('gives an open page every tab', () => {
    expect(panelSubjectOf({ viewer: null, currentUuid: 'p1', pages, objects })).toEqual({
      uuid: 'p1',
      kind: 'page',
      title: 'Reading',
      panels: ALL_RIGHT_PANELS,
    });
  });

  it("gives a database its kind's tabs, over the page behind it", () => {
    const s = panelSubjectOf({ viewer: { uuid: 'db1' }, currentUuid: 'p1', pages, objects });
    expect(s).toEqual({ uuid: 'db1', kind: 'database', title: 'Books', panels: ['links', 'agent', 'history'] });
  });

  it('gives an object of no kind the default tabs', () => {
    const s = panelSubjectOf({ viewer: { uuid: 'a1' }, currentUuid: null, pages, objects });
    expect(s?.kind).toBeNull();
    expect(s?.panels).toEqual(DEFAULT_OBJECT_PANELS);
  });
});
