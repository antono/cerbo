import { describe, expect, it } from 'vitest';
import { buildSessionView } from './feed';
import { log } from './fixtures';
import { barSegments, partRows, partTone, pillView, summaryRows, tokens } from './usage';

describe('context pill', () => {
  it('writes token counts short', () => {
    expect([137, 1000, 1500, 74_000, 1_250_000].map(tokens)).toEqual(['137', '1k', '1.5k', '74k', '1.3M']);
  });

  it('shows the share of the window and how full it is', () => {
    expect(pillView({ used: 74_000, size: 200_000 })).toMatchObject({ text: '37%', level: 'ok' });
    expect(pillView({ used: 150_000, size: 200_000 })).toMatchObject({ text: '75%', level: 'filling' });
    expect(pillView({ used: 185_000, size: 200_000 })).toMatchObject({ text: '93%', level: 'full' });
    expect(pillView({ used: 300_000, size: 200_000 }).percent).toBe(100);
    expect(pillView({ used: 74_000 })).toMatchObject({ text: '74k', percent: null, level: 'ok' });
  });

  it('sums up the report, biggest part first', () => {
    const u = {
      used: 3000,
      size: 131_072,
      spent: 9000,
      cost_micro_usd: 137_000,
      parts: [
        { label: 'System prompt', tokens: 700 },
        { label: 'Tools', tokens: 1900 },
        { label: 'Conversation', tokens: 400 },
      ],
    };
    expect(summaryRows(u)).toEqual([
      { label: 'Spent in this session', value: '9k' },
      { label: 'Cost', value: '$0.14' },
    ]);
    expect(summaryRows({ used: 1 })).toEqual([]);
    expect(partRows(u).map((p) => [p.label, p.share])).toEqual([
      ['Tools', 63],
      ['System prompt', 23],
      ['Conversation', 13],
    ]);
    expect(partRows({ used: 1 })).toEqual([]);
  });

  it('gives each part a stable colour of its own', () => {
    expect(partTone('Tools')).toBe('violet');
    expect(partTone('System prompt')).toBe('indigo');
    expect(partTone('Conversation')).toBe('sky');
    expect(partTone('Something else')).toBe(partTone('Something else'));
  });

  it('draws the window as parts plus room left', () => {
    const u = {
      used: 74_000,
      size: 200_000,
      parts: [
        { label: 'System prompt', tokens: 1_370 },
        { label: 'Tools', tokens: 60_000 },
        { label: 'Conversation', tokens: 12_630 },
      ],
    };
    const segments = barSegments(u);
    expect(segments.map((s) => [s.key, s.tone])).toEqual([
      ['part:Tools', 'violet'],
      ['part:Conversation', 'sky'],
      ['part:System prompt', 'indigo'],
      ['free', 'free'],
    ]);
    expect(segments.reduce((a, s) => a + s.share, 0)).toBeCloseTo(100, 1);
    expect(segments.find((s) => s.key === 'free')?.tokens).toBe('126k');
  });

  it('shows what the parts miss as Other, and the use when there are no parts', () => {
    const other = barSegments({ used: 10_000, size: 20_000, parts: [{ label: 'Tools', tokens: 6_000 }] });
    expect(other.map((s) => [s.key, s.tone])).toEqual([
      ['part:Tools', 'violet'],
      ['other', 'other'],
      ['free', 'free'],
    ]);
    expect(barSegments({ used: 4_000, size: 10_000 }).map((s) => [s.key, s.tone])).toEqual([
      ['used', 'used'],
      ['free', 'free'],
    ]);
    expect(barSegments({ used: 4_000 }).map((s) => [s.key, s.tone])).toEqual([['used', 'used']]);
    expect(barSegments({ used: 0 })).toEqual([]);
  });

  it('the view keeps the last report', () => {
    expect(buildSessionView([]).usage).toBeNull();
    const view = buildSessionView(
      log({ type: 'usage', used: 10, size: 100 }, { type: 'usage', used: 20, size: 100, estimated: true }),
    );
    expect(view.usage).toEqual({ used: 20, size: 100, estimated: true });
  });
});
