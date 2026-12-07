import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  DRAFT_TIMEOUT_MS,
  changedNote,
  cleanBody,
  commitChanges,
  draftNote,
  exitCommit,
  isConflict,
  loadDraftRequest,
  messagePreview,
  requestBody,
  type DraftRequest,
  type Invoke,
} from './git-commit';

// Spec `vault-git` "Agent drafts the commit message" (change `add-vault-git`,
// task 9.2): subject and trailers at once, the agent's body when it comes,
// and never a wait of more than 30 seconds.

const REQUEST: DraftRequest = {
  subject: 'Edit Berlin trip',
  trailers: ['Cerbo-Format: 1', 'Cerbo-Trigger: user', 'Cerbo-Object: page 0137 edited "Berlin trip"'],
  diffs: [],
  omitted: [],
  prompt: 'Write the body…',
  fingerprint: '0000000000000137',
};

function fakeInvoke(answers: Record<string, (args?: Record<string, unknown>) => Promise<unknown>>) {
  const seen: { cmd: string; args?: Record<string, unknown> }[] = [];
  const invoke = (async (cmd: string, args?: Record<string, unknown>) => {
    seen.push({ cmd, args });
    const answer = answers[cmd];
    if (!answer) throw new Error(`unexpected ${cmd}`);
    return answer(args);
  }) as Invoke;
  return { invoke, seen };
}

afterEach(() => {
  vi.useRealTimers();
});

describe('Commit dialog', () => {
  it('loads subject and trailers, or null with nothing to commit', async () => {
    const { invoke, seen } = fakeInvoke({ git_draft_request: async () => REQUEST });
    expect(await loadDraftRequest(invoke, 'v')).toEqual(REQUEST);
    expect(seen[0]).toEqual({ cmd: 'git_draft_request', args: { vaultId: 'v' } });
    const none = fakeInvoke({ git_draft_request: async () => null });
    expect(await loadDraftRequest(none.invoke, 'v')).toBeNull();
  });

  it('Draft arrives: the body is the agent’s text', async () => {
    const { invoke, seen } = fakeInvoke({ git_draft_body: async () => 'Planned the second day.\n' });
    const answer = await requestBody(invoke, 'v', 'opencode', REQUEST.prompt);
    expect(answer).toEqual({ state: { status: 'drafted' }, body: 'Planned the second day.' });
    expect(seen[0]).toEqual({ cmd: 'git_draft_body', args: { vaultId: 'v', agent: 'opencode', prompt: REQUEST.prompt } });
  });

  it('No agent: an empty body at once, and no request', async () => {
    const { invoke, seen } = fakeInvoke({});
    expect(await requestBody(invoke, 'v', null, REQUEST.prompt)).toEqual({ state: { status: 'noAgent' }, body: '' });
    expect(seen).toEqual([]);
    expect(draftNote({ status: 'noAgent' })).toContain('without a description');
  });

  it('gives up on the draft after 30 seconds', async () => {
    vi.useFakeTimers();
    const { invoke } = fakeInvoke({ git_draft_body: () => new Promise(() => {}) });
    const pending = requestBody(invoke, 'v', 'opencode', REQUEST.prompt);
    await vi.advanceTimersByTimeAsync(DRAFT_TIMEOUT_MS - 1);
    let settled = false;
    void pending.then(() => (settled = true));
    await Promise.resolve();
    expect(settled).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(await pending).toEqual({ state: { status: 'timedOut' }, body: '' });
    expect(DRAFT_TIMEOUT_MS).toBe(30_000);
    expect(draftNote({ status: 'timedOut' })).toContain('30 seconds');
  });

  it('a failed draft leaves the body to the person', async () => {
    const { invoke } = fakeInvoke({ git_draft_body: async () => Promise.reject({ code: 'failed', message: 'the agent did not start' }) });
    const answer = await requestBody(invoke, 'v', 'opencode', REQUEST.prompt);
    expect(answer).toEqual({ state: { status: 'failed', message: 'the agent did not start' }, body: '' });
    expect(draftNote(answer.state)).toContain('the agent did not start');
  });

  it('drops a code fence and lines only Cerbo writes', () => {
    expect(cleanBody('```\nPlanned day two.\nCerbo-Object: page x trashed "X"\nCo-authored-by: A <a@b>\n```')).toBe('Planned day two.');
    expect(cleanBody('  Plain.  ')).toBe('Plain.');
  });

  it('previews the message as committed', () => {
    expect(messagePreview(REQUEST, 'Day two.')).toBe(`Edit Berlin trip\n\nDay two.\n\n${REQUEST.trailers.join('\n')}`);
    expect(messagePreview(REQUEST, '  ')).toBe(`Edit Berlin trip\n\n${REQUEST.trailers.join('\n')}`);
  });

  it('commits with the body, or none when it is empty', async () => {
    const { invoke, seen } = fakeInvoke({ git_commit: async () => ({ committed: true }) });
    await commitChanges(invoke, 'v', ' Day two. ', REQUEST.fingerprint);
    await commitChanges(invoke, 'v', '   ');
    expect(seen.map((s) => s.args)).toEqual([
      { vaultId: 'v', body: 'Day two.', expected: '0000000000000137' },
      { vaultId: 'v', body: null, expected: null },
    ]);
  });

  it('changes that came while the dialog was open are shown, not committed', () => {
    expect(isConflict({ code: 'conflict', message: 'the vault changed' })).toBe(true);
    expect(isConflict({ code: 'failed', message: 'no identity' })).toBe(false);
    expect(isConflict('conflict')).toBe(false);
    const after: DraftRequest = {
      ...REQUEST,
      subject: 'Edit 2 pages',
      trailers: [...REQUEST.trailers, 'Cerbo-Object: page 0138 created "Visa"'],
      fingerprint: '0000000000000138',
    };
    expect(changedNote(REQUEST, after)).toContain('1 new or different change');
    expect(changedNote(REQUEST, after)).toContain('Nothing was committed');
    expect(changedNote(REQUEST, { ...REQUEST, fingerprint: 'ffffffffffffffff' })).toContain('pages changed again');
    expect(changedNote(REQUEST, null)).toContain('nothing to commit now');
  });

  it('the commit at exit reports a failure instead of throwing', async () => {
    const ok = fakeInvoke({ git_exit_commit: async () => ({ committed: true }) });
    expect(await exitCommit(ok.invoke, 'v')).toEqual({ ok: true, committed: true });
    const bad = fakeInvoke({ git_exit_commit: async () => Promise.reject({ code: 'failed', message: 'no identity' }) });
    expect(await exitCommit(bad.invoke, 'v')).toEqual({ ok: false, message: 'no identity', uncertain: false });
    const late = fakeInvoke({ git_exit_commit: async () => Promise.reject({ code: 'commit_unknown', message: 'no answer' }) });
    expect(await exitCommit(late.invoke, 'v')).toEqual({ ok: false, message: 'no answer', uncertain: true });
    expect(await exitCommit(bad.invoke, null)).toEqual({ ok: true, committed: false });
  });
});
