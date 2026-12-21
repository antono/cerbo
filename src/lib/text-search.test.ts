import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { highlightSegments, TextSearch, type TextResults, type TextSearchState } from './text-search';

const results = (...titles: string[]): TextResults => ({
  hits: titles.map((title) => ({ uuid: title, title, score: 1, matched: ['words'] })),
});

describe('TextSearch', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('searches once after the pause, with the last query', async () => {
    const run = vi.fn(async (q: string) => results(q));
    const states: TextSearchState[] = [];
    const search = new TextSearch((s) => states.push(s), run, 150);
    search.set('b');
    search.set('bo');
    search.set('boiler');
    await vi.advanceTimersByTimeAsync(150);
    expect(run).toHaveBeenCalledTimes(1);
    expect(run).toHaveBeenCalledWith('boiler', 20);
    expect(states.at(-1)).toEqual({ status: 'done', results: results('boiler') });
  });

  it('never lets an older answer replace a newer one', async () => {
    let finishFirst!: (r: TextResults) => void;
    const run = vi
      .fn<(q: string) => Promise<TextResults>>()
      .mockImplementationOnce(() => new Promise((resolve) => (finishFirst = resolve)))
      .mockImplementationOnce(async (q) => results(q));
    const states: TextSearchState[] = [];
    const search = new TextSearch((s) => states.push(s), run, 150);
    search.set('boi');
    await vi.advanceTimersByTimeAsync(150);
    search.set('boiler');
    await vi.advanceTimersByTimeAsync(150);
    finishFirst(results('boi'));
    await vi.runAllTimersAsync();
    expect(states.at(-1)).toEqual({ status: 'done', results: results('boiler') });
    expect(states.some((s) => s.status === 'done' && s.results.hits[0].title === 'boi')).toBe(false);
  });

  it('keeps the last hits while busy and ignores superseded answers', async () => {
    const run = vi
      .fn<(q: string) => Promise<TextResults>>()
      .mockResolvedValueOnce(results('a'))
      .mockRejectedValueOnce({ kind: 'superseded' });
    const states: TextSearchState[] = [];
    const search = new TextSearch((s) => states.push(s), run, 150);
    search.set('aa');
    await vi.advanceTimersByTimeAsync(150);
    search.set('aab');
    expect(states.at(-1)).toEqual({ status: 'busy', results: results('a') });
    await vi.advanceTimersByTimeAsync(150);
    expect(states.at(-1)).toEqual({ status: 'busy', results: results('a') });
  });

  it('reports a failure and clears on an empty query', async () => {
    const run = vi.fn<(q: string) => Promise<TextResults>>().mockRejectedValueOnce({ kind: 'indexBusy', message: 'busy' });
    const states: TextSearchState[] = [];
    const search = new TextSearch((s) => states.push(s), run, 150);
    search.set('x1');
    await vi.advanceTimersByTimeAsync(150);
    expect(states.at(-1)).toEqual({ status: 'failed', message: 'busy', results: null });
    search.set('  ');
    expect(states.at(-1)).toEqual({ status: 'idle' });
  });
});

describe('highlightSegments', () => {
  it('marks the query words, ignoring case and ё', () => {
    expect(highlightSegments('The Boiler was serviced', 'boiler service')).toEqual([
      { text: 'The ', strong: false },
      { text: 'Boiler', strong: true },
      { text: ' was ', strong: false },
      { text: 'service', strong: true },
      { text: 'd', strong: false },
    ]);
    expect(highlightSegments('Ёлка', 'елка')).toEqual([{ text: 'Ёлка', strong: true }]);
  });

  it('skips one-letter words and empty text', () => {
    expect(highlightSegments('a cat', 'a')).toEqual([{ text: 'a cat', strong: false }]);
    expect(highlightSegments('', 'cat')).toEqual([]);
  });
});
