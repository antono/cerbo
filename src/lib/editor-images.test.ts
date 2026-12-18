import { ensureSyntaxTree } from '@codemirror/language';
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ convertFileSrc: (path: string) => `asset://localhost/${path}` }));

import { computeImages } from './editor-images.js';
import { makeState } from './markdown-editor-state.js';
import { resolveImageSource } from './markdown/cerbo-images';

const UUID = 'a7000137-0000-4000-8000-000000000001';
const objects = [
  { uuid: UUID, title: 'dot.png', objectType: 'Attachment', file: '/v/dot.png' },
  { uuid: 'a7000137-0000-4000-8000-000000000002', title: 'big.png', objectType: 'Attachment', notDownloaded: true },
];
const lookups = () => ({ vaultId: null, objects, vaultPath: '/vault', slug: 'page' });

function decorations(doc: string, caret: number, unknown = vi.fn()) {
  const state = makeState(doc, { theme: 'light' }).update({ selection: { anchor: caret } }).state;
  ensureSyntaxTree(state, doc.length, 5000);
  const set = computeImages(state, { lookups, onUnknownObject: unknown });
  const out: { from: number; to: number; block: boolean; kind: string }[] = [];
  for (const c = set.iter(); c.value; c.next()) {
    const w = (c.value.spec as { widget?: { shown: { kind: string } } }).widget;
    out.push({ from: c.from, to: c.to, block: !!(c.value.spec as { block?: boolean }).block, kind: w?.shown.kind ?? '' });
  }
  return out;
}

describe('the shared image resolver', () => {
  it('resolves attachments, assets, pending and plain sources', () => {
    expect(resolveImageSource(`cerbo:///${UUID}`, 'x', lookups())).toEqual({ kind: 'image', src: 'asset://localhost//v/dot.png', uuid: UUID });
    expect(resolveImageSource('cerbo:///a7000137-0000-4000-8000-000000000002', 'big', lookups())).toMatchObject({ kind: 'not-downloaded' });
    expect(resolveImageSource('cerbo:///a7000137-0000-4000-8000-0000000000ff', '', lookups())).toMatchObject({ kind: 'pending' });
    expect(resolveImageSource('assets/a.png', '', lookups())).toMatchObject({ kind: 'image' });
    expect(resolveImageSource('https://x.test/a.png', '', lookups())).toEqual({ kind: 'plain' });
  });
});

describe('editor image widgets', () => {
  const doc = `intro\n\n![plan](cerbo:///${UUID})\n\nend\n`;
  const line = doc.indexOf('![plan]');
  const lineEnd = line + `![plan](cerbo:///${UUID})`.length;

  it('replaces an image-only line by the picture with the caret elsewhere', () => {
    expect(decorations(doc, doc.length)).toEqual([{ from: line, to: lineEnd, block: true, kind: 'image' }]);
  });
  it('keeps the markdown and shows the picture below it with the caret on the line', () => {
    expect(decorations(doc, line + 3)).toEqual([{ from: lineEnd, to: lineEnd, block: true, kind: 'image' }]);
    expect(decorations(doc, line)).toHaveLength(1);
    expect(decorations(doc, line)[0].from).toBe(lineEnd);
  });
  it('shows an https image, never touching the text of a line with other words', () => {
    const d = 'see ![x](https://x.test/a.png) here\n';
    expect(decorations(d, 0)).toEqual([{ from: d.indexOf('\n'), to: d.indexOf('\n'), block: true, kind: 'image' }]);
  });
  it('shows the not-downloaded placeholder', () => {
    const d = '![big](cerbo:///a7000137-0000-4000-8000-000000000002)\n\nx\n';
    expect(decorations(d, d.length)[0].kind).toBe('not-downloaded');
  });
  it('draws nothing for a pending attachment and reports it', () => {
    const unknown = vi.fn();
    const d = '![x](cerbo:///a7000137-0000-4000-8000-0000000000ff)\n\nx\n';
    expect(decorations(d, d.length, unknown)).toEqual([]);
    expect(unknown).toHaveBeenCalledWith('a7000137-0000-4000-8000-0000000000ff');
  });
});
