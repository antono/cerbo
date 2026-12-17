import { describe, expect, it } from 'vitest';
import { compareCells, parseCellNumber } from './markdown-tables';

describe('parseCellNumber', () => {
  it.each([
    ['137', 137],
    ['-137', -137],
    ['−137', -137],
    ['1.5', 1.5],
    ['1,5', 1.5],
    ['1,234', 1234],
    ['1,234,567', 1234567],
    ['1 234,50', 1234.5],
    ['1.234,50', 1234.5],
    ['1,234.50', 1234.5],
    ['$137', 137],
    ['137 €', 137],
    ['13.7%', 13.7],
  ])('%s → %d', (text, n) => {
    expect(parseCellNumber(text)).toBe(n);
  });

  it.each(['', 'abc', 'v1.2', '137 apples', '2026-12-17', '1.2.3'])('%s is no number', (text) => {
    expect(parseCellNumber(text)).toBeNull();
  });
});

describe('compareCells', () => {
  const sorted = (cells: string[]) => [...cells].sort(compareCells);

  it('orders numbers by value, not as text', () => {
    expect(sorted(['137', '9', '-1', '1,5'])).toEqual(['-1', '1,5', '9', '137']);
  });

  it('orders text naturally and ignores case', () => {
    expect(sorted(['item10', 'Item2', 'item1'])).toEqual(['item1', 'Item2', 'item10']);
  });

  it('puts empty cells last', () => {
    expect(sorted(['b', '', 'a'])).toEqual(['a', 'b', '']);
  });
});
