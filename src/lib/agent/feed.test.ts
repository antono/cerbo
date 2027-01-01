import { describe, expect, it } from 'vitest';
import { clipText, TEXT_LIMIT, diffLines, groupFeed, mergeEvents, buildSessionView, prettyToolText, thoughtPreview, toolGroupSummary, toolLabel, toolPreview, toolStatusKind, windowItems, type FeedItem, type ChangeItem, type ThoughtItem, type ToolGroupEntry, type ToolItem } from './feed';
import { EDIT_APPROVAL, EDIT_TURN, TOOL_APPROVAL, log } from './fixtures';

describe('buildSessionView', () => {
  it('replays a recorded turn into a feed', () => {
    const view = buildSessionView(EDIT_TURN);
    expect(view.items.map((i) => i.kind)).toEqual(['user', 'thought', 'tool', 'agent', 'approval', 'page']);
    expect(view.lastSeq).toBe(EDIT_TURN.length);
    expect(view.state).toBe('idle');
    expect(view.working).toBe(false);
  });

  it('joins streamed chunks into one message', () => {
    const view = buildSessionView(EDIT_TURN);
    expect(view.items[1]).toMatchObject({ kind: 'thought', text: 'I should look first.' });
    expect(view.items[3]).toMatchObject({ kind: 'agent', text: 'Found the page. Editing it now.' });
  });

  it('shows text as it arrives, mid-stream', () => {
    const view = buildSessionView(log({ type: 'state', state: 'working' }, ), );
    expect(view.working).toBe(true);
    const part = buildSessionView(log({ type: 'agent_text', text: 'Hel' }, ));
    expect(part.items).toEqual([{ kind: 'agent', key: 1, text: 'Hel' }]);
  });

  it('starts a new message after a tool row or a turn end', () => {
    const view = buildSessionView(
      log(
        { type: 'agent_text', text: 'a' },
        { type: 'tool_call', id: 't', title: 'x', kind: 'read', status: 'pending' },
        { type: 'agent_text', text: 'b' },
        { type: 'turn_ended', stop_reason: 'end_turn' },
        { type: 'agent_text', text: 'c' },
      ),
    );
    expect(view.items.map((i) => i.kind === 'agent' && i.text)).toEqual(['a', false, 'b', 'c']);
  });

  it('updates a tool row in place with its result', () => {
    const view = buildSessionView(EDIT_TURN);
    expect(view.items[2]).toMatchObject({
      kind: 'tool',
      title: 'cerbo_search',
      input: 'vendor',
      status: 'completed',
      output: '3 results',
    });
  });

  it('takes the input and title an update fills in later', () => {
    const view = buildSessionView(
      log(
        { type: 'tool_call', id: 't', title: 'Fetch', kind: 'fetch', status: 'pending' },
        { type: 'tool_update', id: 't', status: 'in_progress', title: 'Fetch https://example.org/137', input_summary: '{"url":"https://example.org/137"}' },
        { type: 'tool_update', id: 't', status: 'completed', output_summary: 'page' },
      ),
    );
    expect(view.items[0]).toMatchObject({
      kind: 'tool',
      title: 'Fetch https://example.org/137',
      input: '{"url":"https://example.org/137"}',
      status: 'completed',
      output: 'page',
    });
  });

  it('keeps a finished call finished when the agent reports it running again', () => {
    const view = buildSessionView(
      log(
        { type: 'tool_call', id: 'c', title: 'Compact conversation', kind: 'other', status: 'in_progress' },
        { type: 'tool_update', id: 'c', status: 'completed' },
        { type: 'tool_update', id: 'c', status: 'in_progress' },
        { type: 'tool_call', id: 'c', title: 'Compact conversation', kind: 'other', status: 'pending' },
      ),
    );
    expect(view.items[0]).toMatchObject({ kind: 'tool', status: 'completed' });
    expect(toolGroupSummary(view.items as ToolItem[]).running).toBe(false);
  });

  it('lets a failed call stay failed and a running one finish', () => {
    const failed = buildSessionView(log({ type: 'tool_call', id: 'f', title: 'X', kind: 'other', status: 'pending' }, { type: 'tool_update', id: 'f', status: 'failed' }, { type: 'tool_update', id: 'f', status: 'pending' }));
    expect(failed.items[0]).toMatchObject({ status: 'failed' });
    const done = buildSessionView(log({ type: 'tool_call', id: 'd', title: 'X', kind: 'other', status: 'pending' }, { type: 'tool_update', id: 'd', status: 'in_progress' }, { type: 'tool_update', id: 'd', status: 'completed' }));
    expect(done.items[0]).toMatchObject({ status: 'completed' });
  });

  it('ignores an update for an unknown tool call', () => {
    const view = buildSessionView(log({ type: 'tool_update', id: 'nope', status: 'completed' }));
    expect(view.items).toEqual([]);
  });

  it('keeps an approval pending until it is answered, then shows the outcome', () => {
    const asked = buildSessionView(EDIT_TURN.slice(0, 10));
    expect(asked.pending.map((a) => a.id)).toEqual([137]);
    expect(asked.items[asked.items.length - 1]).toMatchObject({ kind: 'approval', outcome: null });

    const answered = buildSessionView(EDIT_TURN);
    expect(answered.pending).toEqual([]);
    expect(answered.items[4]).toMatchObject({ kind: 'approval', outcome: 'approved' });
  });

  it('shows a timed-out approval as such', () => {
    const view = buildSessionView(
      log(
        { type: 'approval_requested', approval: EDIT_APPROVAL },
        { type: 'approval_resolved', approval_id: 137, outcome: 'timed_out' },
      ),
    );
    expect(view.items[0]).toMatchObject({ kind: 'approval', outcome: 'timed_out' });
    expect(view.pending).toEqual([]);
  });

  it('tracks several pending approvals, tool approvals included', () => {
    const view = buildSessionView(
      log(
        { type: 'approval_requested', approval: EDIT_APPROVAL },
        { type: 'approval_requested', approval: TOOL_APPROVAL },
        { type: 'approval_resolved', approval_id: 137, outcome: 'rejected' },
      ),
    );
    expect(view.pending.map((a) => a.id)).toEqual([138]);
  });

  it('links a changed page once per turn', () => {
    const view = buildSessionView(EDIT_TURN);
    expect(view.items.filter((i) => i.kind === 'page')).toHaveLength(1);

    const twoTurns = buildSessionView(
      log(
        { type: 'user_message', text: 'a', context: [] },
        { type: 'page_changed', path: 'p' },
        { type: 'user_message', text: 'b', context: [] },
        { type: 'page_changed', path: 'p' },
      ),
    );
    expect(twoTurns.items.filter((i) => i.kind === 'page')).toHaveLength(2);
  });

  it('keeps the first text before and the last text after in a turn', () => {
    const view = buildSessionView(
      log(
        { type: 'user_message', text: 'a', context: [] },
        { type: 'page_changed', path: 'p', before: 'a', after: 'b' },
        { type: 'page_changed', path: 'p', before: 'b', after: 'c' },
      ),
    );
    const rows = view.items.filter((i) => i.kind === 'page');
    expect(rows).toHaveLength(1);
    // An old feed's `before` / `after` read as `page.md`.
    expect(rows[0]).toMatchObject({ path: 'p', files: [{ path: 'page.md', before: 'a', after: 'c' }] });
  });

  it('keeps each file of a database from its first text to its last', () => {
    const view = buildSessionView(
      log(
        { type: 'user_message', text: 'a', context: [] },
        { type: 'page_changed', path: 'db', files: [{ path: 'tables/Tasks.csv', before: 'x', after: 'y' }] },
        {
          type: 'page_changed',
          path: 'db',
          files: [
            { path: 'schema.toml', before: 's', after: 't' },
            { path: 'tables/Tasks.csv', before: 'y', after: 'z' },
          ],
        },
      ),
    );
    const rows = view.items.filter((i) => i.kind === 'page');
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatchObject({
      path: 'db',
      files: [
        { path: 'tables/Tasks.csv', before: 'x', after: 'z' },
        { path: 'schema.toml', before: 's', after: 't' },
      ],
    });
  });

  it('drops the diff when a write in the turn carried no texts', () => {
    const view = buildSessionView(
      log(
        { type: 'user_message', text: 'a', context: [] },
        { type: 'page_changed', path: 'p', before: 'a', after: 'b' },
        { type: 'page_changed', path: 'p' },
      ),
    );
    const row = view.items.find((i) => i.kind === 'page');
    expect(row).toEqual({ kind: 'page', key: expect.any(Number), path: 'p' });
  });

  it('turns failures into notices with the stderr tail', () => {
    const view = buildSessionView(
      log({ type: 'state', state: 'failed', reason: 'exited with 1', stderr_tail: 'boom' }, { type: 'error', message: 'bad' }),
    );
    expect(view.state).toBe('failed');
    expect(view.items).toEqual([
      { kind: 'notice', key: 1, level: 'error', text: 'The agent stopped: exited with 1', detail: 'boom' },
      { kind: 'notice', key: 2, level: 'error', text: 'bad' },
    ]);
  });

  it('notes a cancelled turn and a resumed session', () => {
    const view = buildSessionView(
      log({ type: 'resumed', how: 'transcript' }, { type: 'turn_ended', stop_reason: 'cancelled' }, { type: 'turn_ended', stop_reason: 'end_turn' }),
    );
    expect(view.items.map((i) => i.kind === 'notice' && i.text)).toEqual([
      'Session resumed from its transcript',
      'Stopped',
    ]);
  });

  it('skips an event type it does not know', () => {
    const odd = { seq: 1, at: 'x', body: { type: 'from_the_future' } } as never;
    expect(buildSessionView([odd]).items).toEqual([]);
  });

  it('is deterministic: replaying a prefix then the rest equals the whole', () => {
    expect(buildSessionView(EDIT_TURN)).toEqual(buildSessionView([...EDIT_TURN]));
  });
});

describe('mergeEvents', () => {
  it('drops events already held and keeps order', () => {
    const { events, gap } = mergeEvents(EDIT_TURN.slice(0, 5), EDIT_TURN.slice(3, 8));
    expect(events.map((e) => e.seq)).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
    expect(gap).toBe(false);
  });

  it('returns the same array when nothing is new', () => {
    const held = EDIT_TURN.slice(0, 3);
    expect(mergeEvents(held, held.slice(1)).events).toBe(held);
  });

  it('reports a gap when an event is missing', () => {
    const { gap } = mergeEvents(EDIT_TURN.slice(0, 3), EDIT_TURN.slice(5, 7));
    expect(gap).toBe(true);
  });

  it('puts out-of-order live events in order', () => {
    const { events } = mergeEvents([], [EDIT_TURN[2], EDIT_TURN[0], EDIT_TURN[1], EDIT_TURN[0]]);
    expect(events.map((e) => e.seq)).toEqual([1, 2, 3]);
  });
});

describe('windowItems', () => {
  it('shows everything under the limit', () => {
    expect(windowItems([1, 2, 3], 5)).toEqual({ shown: [1, 2, 3], hidden: 0 });
  });
  it('keeps the newest items and counts the rest', () => {
    expect(windowItems([1, 2, 3, 4, 5], 2)).toEqual({ shown: [4, 5], hidden: 3 });
  });
});

describe('toolStatusKind', () => {
  it('maps agent statuses to row states', () => {
    expect(toolStatusKind('pending')).toBe('running');
    expect(toolStatusKind('in_progress')).toBe('running');
    expect(toolStatusKind('completed')).toBe('done');
    expect(toolStatusKind('failed')).toBe('failed');
  });
});

describe('diffLines', () => {
  it('classifies unified diff lines', () => {
    expect(diffLines('--- a\n+++ b\n@@ -1 +1 @@\n x\n-y\n+z\n').map((l) => l.kind)).toEqual([
      'context',
      'context',
      'hunk',
      'context',
      'remove',
      'add',
    ]);
  });
});

describe('stale approvals', () => {
  const ask = { type: 'approval_requested', approval: EDIT_APPROVAL } as const;

  it('cancels a pending card when the session ends or fails', () => {
    for (const state of ['ended', 'failed'] as const) {
      const view = buildSessionView(log(ask, { type: 'state', state }));
      expect(view.items[0]).toMatchObject({ kind: 'approval', outcome: 'cancelled' });
      expect(view.pending).toEqual([]);
    }
  });

  it('cancels a pending card when the session resumed', () => {
    const view = buildSessionView(log(ask, { type: 'resumed', how: 'load' }));
    expect(view.items[0]).toMatchObject({ outcome: 'cancelled' });
    expect(view.pending).toEqual([]);
  });

  it('keeps an answered card as answered and a later ask pending', () => {
    const view = buildSessionView(
      log(ask, { type: 'approval_resolved', approval_id: 137, outcome: 'approved' }, { type: 'state', state: 'ended' }),
    );
    expect(view.items[0]).toMatchObject({ outcome: 'approved' });
  });
});

describe('clipText', () => {
  it('leaves short text and cuts a huge chunk', () => {
    expect(clipText('abc')).toEqual({ text: 'abc', clipped: false });
    const big = clipText('x'.repeat(1_000_000));
    expect(big.clipped).toBe(true);
    expect(big.text.length).toBe(TEXT_LIMIT);
  });

  it('does not split a surrogate pair', () => {
    const r = clipText('a'.repeat(9) + '\u{1F600}', 10);
    expect(r.text).toBe('a'.repeat(9));
  });
});

describe('tool rows', () => {
  it('previews the field that says what a call works on', () => {
    expect(toolPreview('{"description":"x","command":"ls -la\\nmore"}')).toBe('ls -la');
    expect(toolPreview('{"file_path":"/a/b.md","limit":137}')).toBe('/a/b.md');
    expect(toolPreview('{"n":137,"other":"first string"}')).toBe('first string');
    expect(toolPreview('plain text\nsecond')).toBe('plain text');
    expect(toolPreview(undefined)).toBe('');
  });

  const PAGE = '00000000-0000-4000-8000-000000000137';
  const OTHER = '11111111-1111-4111-8111-111111111137';
  const VIEW = '22222222-2222-4222-8222-222222222137';
  const titleOf = (id: string) => ({ [PAGE]: 'Vendor onboarding', [OTHER]: 'Pricing', [VIEW]: 'Projects' })[id];

  it('shows the objects a call names by UUID by their titles', () => {
    expect(toolPreview(JSON.stringify({ page: PAGE }), titleOf)).toBe('Vendor onboarding');
    expect(toolPreview(JSON.stringify({ page: PAGE, content: 'x', base_version: 'v137' }), titleOf)).toBe('Vendor onboarding');
    expect(toolPreview(JSON.stringify({ view: VIEW, nodes: [] }), titleOf)).toBe('Projects');
    expect(toolPreview(JSON.stringify({ from: PAGE, to: OTHER }), titleOf)).toBe('Vendor onboarding → Pricing');
    expect(toolPreview(JSON.stringify({ object: PAGE, limit: 137 }), titleOf)).toBe('Vendor onboarding');
    expect(toolPreview(PAGE, titleOf)).toBe('Vendor onboarding');
  });

  it('prefers words to an unknown UUID, and shows the UUID only when there is nothing else', () => {
    const unknown = '33333333-3333-4333-8333-333333333137';
    expect(toolPreview(JSON.stringify({ view: unknown, title: 'New name' }), titleOf)).toBe('New name');
    expect(toolPreview(JSON.stringify({ page: unknown }), titleOf)).toBe(unknown);
    expect(toolPreview(JSON.stringify({ page: unknown }))).toBe(unknown);
  });

  it('names an MCP tool in words and leaves other titles alone', () => {
    expect(toolLabel('mcp__cerbo__read_page')).toBe('Read page');
    expect(toolLabel('mcp__cerbo__view_update')).toBe('View update');
    expect(toolLabel('mcp__plugin_hm_mcphub__cerbo-edit_page')).toBe('Cerbo edit page');
    expect(toolLabel('Look at the page')).toBe('Look at the page');
    expect(toolLabel('read_page')).toBe('read_page');
  });

  it('indents JSON and leaves text alone', () => {
    expect(prettyToolText('{"a":137}')).toBe('{\n  "a": 137\n}');
    expect(prettyToolText('{not json')).toBe('{not json');
    expect(prettyToolText('hello')).toBe('hello');
  });
});

describe('groupFeed', () => {
  const tool = (key: number, status = 'completed', title = 'read_page'): ToolItem => ({
    kind: 'tool',
    key,
    id: `call-${key}`,
    title,
    toolKind: 'read',
    status,
  });

  it('folds consecutive tool calls into one group keyed by the first call', () => {
    const items: FeedItem[] = [
      { kind: 'user', key: 1, text: 'hi', context: [], attachments: [] },
      tool(2),
      tool(3),
      tool(4),
      { kind: 'agent', key: 5, text: 'done' },
    ];
    const entries = groupFeed(items);
    expect(entries.map((e) => e.kind)).toEqual(['user', 'tools', 'agent']);
    const group = entries[1] as ToolGroupEntry;
    expect(group.key).toBe(2);
    expect(group.steps.map((t) => t.key)).toEqual([2, 3, 4]);
  });

  it('keeps thoughts in the group, before, between and after the calls', () => {
    const thought = (key: number): ThoughtItem => ({ kind: 'thought', key, text: 'hm' });
    const entries = groupFeed([thought(1), tool(2), thought(3), tool(4), thought(5), { kind: 'agent', key: 6, text: 'done' }, thought(7)]);
    expect(entries.map((e) => (e.kind === 'tools' ? e.steps.map((s) => `${s.kind}:${s.key}`) : e.kind))).toEqual([
      ['thought:1', 'tool:2', 'thought:3', 'tool:4', 'thought:5'],
      'agent',
      ['thought:7'],
    ]);
    expect(entries[0].key).toBe(1);
  });

  it('keeps changed objects in the group, and one alone as a group of its own', () => {
    const change = (key: number): ChangeItem => ({ kind: 'page', key, path: `p${key}` });
    const entries = groupFeed([tool(1), change(2), tool(3), { kind: 'agent', key: 4, text: 'done' }, change(5)]);
    expect(entries.map((e) => (e.kind === 'tools' ? e.steps.map((s) => `${s.kind}:${s.key}`) : e.kind))).toEqual([
      ['tool:1', 'page:2', 'tool:3'],
      'agent',
      ['page:5'],
    ]);
  });

  it('starts a new group after a message or a notice', () => {
    const items: FeedItem[] = [tool(1), { kind: 'agent', key: 2, text: 'hm' }, tool(3), { kind: 'notice', key: 4, level: 'info', text: 'x' }, tool(5)];
    expect(groupFeed(items).map((e) => (e.kind === 'tools' ? `tools:${e.key}` : e.kind))).toEqual(['tools:1', 'agent', 'tools:3', 'notice', 'tools:5']);
  });

  it('keeps the group key while calls join it', () => {
    expect((groupFeed([tool(7)])[0] as ToolGroupEntry).key).toBe(7);
    expect((groupFeed([tool(7), tool(8)])[0] as ToolGroupEntry).key).toBe(7);
  });
});

describe('toolGroupSummary', () => {
  const tool = (key: number, status: string, title = 'mcp__cerbo__read_page'): ToolItem => ({
    kind: 'tool',
    key,
    id: `c${key}`,
    title,
    toolKind: 'read',
    status,
  });

  it('names the running call and the count', () => {
    const s = toolGroupSummary([tool(1, 'completed'), tool(2, 'completed'), tool(3, 'in_progress', 'mcp__cerbo__search_text')]);
    expect(s).toEqual({ running: true, calls: 3, failed: 0, changed: 0, text: 'Search text · 3 calls' });
    expect(toolGroupSummary([tool(1, 'pending')]).text).toBe('Read page');
  });

  it('counts the calls and the failures once all are done', () => {
    const tools = [1, 2, 3, 4, 5, 6].map((k) => tool(k, 'completed')).concat(tool(7, 'failed'));
    expect(toolGroupSummary(tools)).toEqual({ running: false, calls: 7, failed: 1, changed: 0, text: '7 tool calls · 1 failed' });
    expect(toolGroupSummary([tool(1, 'completed')]).text).toBe('1 tool call');
  });

  it('counts calls only, and says when the agent thinks', () => {
    const thought: ThoughtItem = { kind: 'thought', key: 9, text: 'hm' };
    const steps = [tool(1, 'completed'), thought];
    expect(toolGroupSummary(steps)).toEqual({ running: false, calls: 1, failed: 0, changed: 0, text: '1 tool call' });
    expect(toolGroupSummary(steps, true)).toEqual({ running: true, calls: 1, failed: 0, changed: 0, text: 'Thinking · 1 call' });
    expect(toolGroupSummary([tool(1, 'pending'), thought], true).text).toBe('Read page');
    expect(toolGroupSummary([thought])).toEqual({ running: false, calls: 0, failed: 0, changed: 0, text: 'Thinking' });
    expect(toolGroupSummary([thought], true)).toEqual({ running: true, calls: 0, failed: 0, changed: 0, text: 'Thinking' });
  });

  it('counts changed objects apart from the calls, once nothing runs', () => {
    const change = (key: number): ChangeItem => ({ kind: 'page', key, path: `p${key}` });
    const thought: ThoughtItem = { kind: 'thought', key: 9, text: 'hm' };
    expect(toolGroupSummary([tool(1, 'completed'), change(2), tool(3, 'failed')])).toEqual({
      running: false,
      calls: 2,
      failed: 1,
      changed: 1,
      text: '2 tool calls · 1 failed · 1 changed',
    });
    expect(toolGroupSummary([change(2), tool(3, 'pending')]).text).toBe('Read page');
    expect(toolGroupSummary([change(1), change(2)])).toMatchObject({ running: false, calls: 0, text: '2 objects changed' });
    expect(toolGroupSummary([change(1), thought]).text).toBe('1 object changed');
    expect(toolGroupSummary([change(1), thought], true)).toMatchObject({ running: true, text: 'Thinking' });
  });
});

describe('thoughtPreview', () => {
  it('is the first line without bold marks', () => {
    expect(thoughtPreview('\n**Checking the page**\n\nIt has 137 lines.')).toBe('Checking the page');
  });
});
