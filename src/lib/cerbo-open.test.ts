import { describe, expect, it } from 'vitest';
import { openTarget, type OpenSources } from './cerbo-open';

const PAGE = '00000000-0000-4000-8000-000000000137';
const FILE = '00000000-0000-4000-8000-000000000138';
const VIEW = '00000000-0000-4000-8000-000000000139';
const MEMORY = '00000000-0000-4000-8000-000000000140';

const sources: OpenSources = {
  pages: [{ uuid: PAGE }],
  objects: [
    { uuid: PAGE, title: 'Berlin', objectType: 'Note' },
    { uuid: FILE, title: 'plan.pdf', objectType: 'Attachment' },
    { uuid: VIEW, title: 'Trip', objectType: 'View' },
    // `page_list` excludes memories, so a memory lives only in `objects`.
    { uuid: MEMORY, title: 'Trip rule', objectType: 'Memory' },
  ],
  views: [{ uuid: VIEW }],
};

describe('openTarget', () => {
  it('opens pages, attachments and views each their own way', () => {
    expect(openTarget(PAGE, sources)).toEqual({ kind: 'page', uuid: PAGE });
    expect(openTarget(FILE, sources)).toEqual({ kind: 'attachment', uuid: FILE, title: 'plan.pdf' });
    expect(openTarget(VIEW, sources)).toEqual({ kind: 'view', uuid: VIEW });
  });

  it('opens an agent memory in the page editor', () => {
    expect(openTarget(MEMORY, sources)).toEqual({ kind: 'page', uuid: MEMORY });
    expect(openTarget(MEMORY.toUpperCase(), sources)).toEqual({ kind: 'page', uuid: MEMORY });
  });

  it('opens an object with a viewer plugin in that viewer, before any other way', () => {
    const DB = '00000000-0000-4000-8000-000000000141';
    const withViewers: OpenSources = {
      ...sources,
      objects: [...sources.objects, { uuid: DB, title: 'Library', objectType: 'Database' }],
      viewerFor: (o) => (o.objectType === 'Database' ? 'database' : o.title.endsWith('.pdf') ? 'pdf' : null),
    };
    expect(openTarget(DB, withViewers)).toEqual({ kind: 'viewer', uuid: DB, viewer: 'database' });
    expect(openTarget(FILE, withViewers)).toEqual({ kind: 'viewer', uuid: FILE, viewer: 'pdf' });
    // A page keeps the editor even when a viewer would take it.
    expect(openTarget(PAGE, { ...withViewers, viewerFor: () => 'any' })).toEqual({ kind: 'page', uuid: PAGE });
  });

  it('reads the UUID in any case', () => {
    expect(openTarget(PAGE.toUpperCase(), sources)).toEqual({ kind: 'page', uuid: PAGE });
  });

  it('says when nothing has the UUID', () => {
    const unknown = '00000000-0000-4000-8000-000000000999';
    expect(openTarget(unknown, sources)).toEqual({ kind: 'missing', uuid: unknown });
  });
});
