import { describe, expect, it } from 'vitest';
import { diffCounts, wordDiff } from './word-diff';

const text = (runs: { op: string; text: string }[], drop: string) =>
  runs.filter((r) => r.op !== drop).map((r) => r.text).join('');

describe('wordDiff', () => {
  it('marks a changed word as removed and added between the same text', () => {
    expect(wordDiff('a b c', 'a x c')).toEqual([
      { op: 'same', text: 'a ' },
      { op: 'removed', text: 'b' },
      { op: 'added', text: 'x' },
      { op: 'same', text: ' c' },
    ]);
  });

  it('gives back both texts exactly, line breaks included', () => {
    const before = '# Title\n\nOne line.\nTwo lines.\n';
    const after = '# Title\n\nOne new line.\n\nThree lines.\n';
    const runs = wordDiff(before, after);
    expect(text(runs, 'added')).toBe(before);
    expect(text(runs, 'removed')).toBe(after);
  });

  it('shows a new text as all added and equal texts as unchanged', () => {
    expect(wordDiff('', 'hello')).toEqual([{ op: 'added', text: 'hello' }]);
    expect(diffCounts(wordDiff('same', 'same'))).toEqual({ removed: 0, added: 0 });
  });
});
