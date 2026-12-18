import { describe, expect, it } from 'vitest';
import { compareCells, parseCellNumber, updateEdges } from './markdown-tables';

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

describe('updateEdges', () => {
  /** A wrapper that logs every layout read and attribute write into one shared list. */
  function fakeTable(log: string[], i: number, width: number, visible: number, left = 0) {
    const attrs = new Set<string>();
    const box = {
      hasAttribute: (n: string) => attrs.has(n),
      toggleAttribute: (n: string, on: boolean) => {
        log.push(`write ${i}`);
        if (on) attrs.add(n);
        else attrs.delete(n);
      },
    };
    const scroll = {
      parentElement: box,
      get scrollWidth() {
        log.push(`read ${i}`);
        return width;
      },
      get clientWidth() {
        log.push(`read ${i}`);
        return visible;
      },
      get scrollLeft() {
        log.push(`read ${i}`);
        return left;
      },
    };
    return { box, scroll: scroll as unknown as HTMLElement, attrs };
  }

  it('reads every one of 137 tables before it writes any', () => {
    const log: string[] = [];
    const tables = Array.from({ length: 137 }, (_, i) => fakeTable(log, i, 1000, 300));
    updateEdges(tables.map((t) => t.scroll));
    const firstWrite = log.findIndex((l) => l.startsWith('write'));
    expect(firstWrite).toBe(137 * 3);
    expect(log.slice(0, firstWrite).every((l) => l.startsWith('read'))).toBe(true);
    expect(log.slice(firstWrite).every((l) => l.startsWith('write'))).toBe(true);
    // Scrolled to the start: only the end edge hides part of the table.
    expect(tables.every((t) => t.attrs.has('data-overflow-end') && !t.attrs.has('data-overflow-start'))).toBe(true);
  });

  it('writes only the attributes that change', () => {
    const log: string[] = [];
    const fits = fakeTable(log, 0, 300, 300);
    const wide = fakeTable(log, 1, 1000, 300, 400);
    updateEdges([fits.scroll, wide.scroll]);
    expect(log.filter((l) => l.startsWith('write'))).toEqual(['write 1', 'write 1']);
    log.length = 0;
    updateEdges([fits.scroll, wide.scroll]);
    expect(log.filter((l) => l.startsWith('write'))).toEqual([]);
    expect([...wide.attrs].sort()).toEqual(['data-overflow-end', 'data-overflow-start']);
  });
});
