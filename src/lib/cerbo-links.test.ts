import { ensureSyntaxTree } from '@codemirror/language';
import { describe, expect, it } from 'vitest';
import { type CerboLinkContext, computeCerboLinks } from './cerbo-links.js';
import { makeState } from './markdown-editor-state.js';

const KNOWN = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const GONE = '11111111-2222-3333-4444-555555555555';
const ctx: CerboLinkContext = {
  vaultId: () => '99999999-aaaa-bbbb-cccc-dddddddddddd',
  hasObject: (uuid) => uuid === KNOWN,
  pageUuid: (title) => (title === 'Index' ? KNOWN : undefined),
  open: () => {},
};

/** Styled pieces as `text:state`. */
function styled(doc: string) {
  const state = makeState(doc, { theme: 'light' });
  ensureSyntaxTree(state, doc.length, 5000);
  const set = computeCerboLinks(state, [{ from: 0, to: doc.length }], ctx);
  const out: string[] = [];
  for (const c = set.iter(); c.value; c.next()) {
    out.push(`${doc.slice(c.from, c.to)}:${c.value.spec.attributes['data-cerbo-resolved'] === 'true' ? 'resolved' : 'broken'}`);
  }
  return out;
}

describe('cerbo links in the write mode', () => {
  it('styles a cerbo link to an existing object as resolved', () => {
    expect(styled(`see [Berlin](cerbo:///${KNOWN}) now`)).toEqual(['Berlin:resolved']);
  });
  it('styles a link to an unknown object as broken', () => {
    expect(styled(`see [Gone](cerbo:///${GONE}) now`)).toEqual(['Gone:broken']);
  });
  it('knows the absolute form of the own vault, and leaves other vaults and web links alone', () => {
    expect(styled(`[a](cerbo://99999999-aaaa-bbbb-cccc-dddddddddddd/${KNOWN})`)).toEqual(['a:resolved']);
    expect(styled(`[a](cerbo://88888888-aaaa-bbbb-cccc-dddddddddddd/${KNOWN})`)).toEqual([]);
    expect(styled('[a](https://x.test)')).toEqual([]);
  });
  it('styles wikilinks by page title', () => {
    expect(styled('go [[Index]] or [[Nowhere]] ok')).toEqual(['Index:resolved', 'Nowhere:broken']);
  });
  it('takes no wikilink from empty, unclosed or multi-line brackets', () => {
    expect(styled('[[]] and [[open and [[a\nb]]')).toEqual([]);
  });
});
