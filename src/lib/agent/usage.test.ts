import { describe, expect, it } from 'vitest';
import { buildSessionView } from './feed';
import { log } from './fixtures';
import { partRows, pillView, summaryRows, tokens } from './usage';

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
      { label: 'In the window', value: '3k of 131k' },
      { label: 'Spent in this session', value: '9k' },
      { label: 'Cost', value: '$0.14' },
    ]);
    expect(partRows(u).map((p) => [p.label, p.share])).toEqual([
      ['Tools', 63],
      ['System prompt', 23],
      ['Conversation', 13],
    ]);
    expect(partRows({ used: 1 })).toEqual([]);
  });

  it('the view keeps the last report', () => {
    expect(buildSessionView([]).usage).toBeNull();
    const view = buildSessionView(
      log({ type: 'usage', used: 10, size: 100 }, { type: 'usage', used: 20, size: 100, estimated: true }),
    );
    expect(view.usage).toEqual({ used: 20, size: 100, estimated: true });
  });
});
