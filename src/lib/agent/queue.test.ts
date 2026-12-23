import { describe, expect, it } from 'vitest';
import { dropQueue, enqueue, moveQueue, mustQueue, requeue, restoreDraft, unqueue } from './queue';

const m = (id: number, text = `m${id}`, context = [] as { path: string; title: string; quote?: string }[]) => ({ id, text, context });

describe('message queue', () => {
  it('keeps messages per session in the order they were written', () => {
    let q = enqueue({}, 's1', m(1));
    q = enqueue(q, 's1', m(2));
    q = enqueue(q, 's2', m(3));
    expect(q.s1.map((x) => x.id)).toEqual([1, 2]);
    expect(q.s2.map((x) => x.id)).toEqual([3]);
  });

  it('removes one message and forgets an empty queue', () => {
    const q = enqueue(enqueue({}, 's1', m(1)), 's1', m(2));
    expect(unqueue(q, 's1', 1).s1.map((x) => x.id)).toEqual([2]);
    expect(unqueue(unqueue(q, 's1', 1), 's1', 2)).toEqual({});
    expect(dropQueue(q, 's1')).toEqual({});
  });

  it('puts a failed message back at the head', () => {
    const q = requeue(enqueue({}, 's1', m(2)), 's1', m(1));
    expect(q.s1.map((x) => x.id)).toEqual([1, 2]);
  });

  it('moves a queue to the session that resumed it', () => {
    const q = moveQueue(enqueue({}, 's1', m(1)), 's1', 's2');
    expect(q).toEqual({ s2: [m(1)] });
  });

  it('queues while the agent works or starts, or while older messages wait', () => {
    expect(mustQueue('working', 0)).toBe(true);
    expect(mustQueue('starting', 0)).toBe(true);
    expect(mustQueue('idle', 1)).toBe(true);
    expect(mustQueue('idle', 0)).toBe(false);
    expect(mustQueue('ended', 0)).toBe(false);
    expect(mustQueue(null, 0)).toBe(false);
  });

  it('brings queued messages back into the field before what was typed, pages without duplicates', () => {
    const page = { path: 'p137', title: 'Page 137' };
    const draft = restoreDraft([m(1, 'first', [page]), m(2, 'second', [page])], 'typed');
    expect(draft.text).toBe('first\n\nsecond\n\ntyped');
    expect(draft.context).toEqual([page]);
    expect(restoreDraft([m(1, 'only')], '  ').text).toBe('only');
    // The files of the waiting messages come back too, in order.
    const file = (id: number) => ({ id, name: `f${id}.png`, mimeType: 'image/png', size: 137, blob: new Blob(['x']) });
    const held = restoreDraft([{ ...m(1), attachments: [file(1)] }, m(2), { ...m(3), attachments: [file(2), file(3)] }], '');
    expect(held.attachments.map((a) => a.id)).toEqual([1, 2, 3]);
    expect(draft.attachments).toEqual([]);
    // A quote of the page is a separate entry.
    const quote = { ...page, quote: 'net 137 days' };
    expect(restoreDraft([m(1, 'a', [page, quote]), m(2, 'b', [quote])], '').context).toEqual([page, quote]);
  });
});
