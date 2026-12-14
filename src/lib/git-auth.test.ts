import { describe, expect, it, vi } from 'vitest';
import { AUTH_REQUIRED, credentialArgs, isAuthRequired, remoteLabel, withCredentials, type CredentialsQuestion } from './git-auth';

describe('remoteLabel', () => {
  it('names the host and port the dialog signs in to', () => {
    expect(remoteLabel('http://beast.tail137.ts.net:3333/ann/notes.git')).toEqual({
      host: 'beast.tail137.ts.net:3333',
      url: 'http://beast.tail137.ts.net:3333/ann/notes.git',
    });
    expect(remoteLabel('https://github.com/ann/notes.git')?.host).toBe('github.com');
  });

  it('never shows a user name or token in the URL', () => {
    const label = remoteLabel('https://ann:tok-137@forge.example/ann/notes.git?x=1#y');
    expect(label).toEqual({ host: 'forge.example', url: 'https://forge.example/ann/notes.git' });
  });

  it('gives nothing for a missing or non-http URL', () => {
    expect(remoteLabel(null)).toBeNull();
    expect(remoteLabel('git@github.com:ann/notes.git')).toBeNull();
    expect(remoteLabel('not a url')).toBeNull();
  });
});

// Spec `vault-git-credentials` "Asking for credentials": the desktop asks in
// a dialog when a Sync or a Fetch needs credentials, and runs it again.

const authError = (message = 'authentication failed: the server needs a token') => ({ code: AUTH_REQUIRED, message });

describe('withCredentials', () => {
  it('runs the call once without asking when it works', async () => {
    const call = vi.fn(async () => 'synced');
    const ask = vi.fn();
    await expect(withCredentials(call, ask)).resolves.toBe('synced');
    expect(call).toHaveBeenCalledWith(null);
    expect(ask).not.toHaveBeenCalled();
  });

  it('asks on auth_required and runs again with what was typed', async () => {
    const call = vi.fn(async (typed: { username: string; token: string } | null) => {
      if (!typed) throw authError();
      return `synced as ${typed.username}`;
    });
    const questions: CredentialsQuestion[] = [];
    const ask = vi.fn(async (q: CredentialsQuestion) => {
      questions.push(q);
      return { username: ' ann ', token: 'tok-137' };
    });
    await expect(withCredentials(call, ask)).resolves.toBe('synced as ann');
    expect(call).toHaveBeenLastCalledWith({ username: 'ann', token: 'tok-137' });
    expect(questions).toEqual([{ message: 'authentication failed: the server needs a token', rejected: false }]);
  });

  it('asks again, marked rejected, when the typed token is refused', async () => {
    const call = vi.fn(async (typed: { username: string; token: string } | null) => {
      if (typed?.token !== 'right') throw authError(typed ? 'refused the user name and token' : 'needs a token');
      return 'ok';
    });
    const answers = [{ username: 'ann', token: 'wrong' }, { username: 'ann', token: 'right' }];
    const ask = vi.fn(async (_q: CredentialsQuestion) => answers.shift() ?? null);
    await expect(withCredentials(call, ask)).resolves.toBe('ok');
    expect(ask.mock.calls.map(([q]) => q.rejected)).toEqual([false, true]);
    expect(ask.mock.calls[1][0].message).toBe('refused the user name and token');
  });

  it('gives up with the auth error when the person cancels', async () => {
    const err = authError();
    const call = vi.fn(async () => {
      throw err;
    });
    await expect(withCredentials(call, async () => null)).rejects.toBe(err);
    expect(call).toHaveBeenCalledTimes(1);
  });

  it('passes other errors on without asking', async () => {
    const err = { code: 'failed', message: '2 uncommitted changes' };
    const ask = vi.fn();
    await expect(withCredentials(async () => { throw err; }, ask)).rejects.toBe(err);
    expect(ask).not.toHaveBeenCalled();
  });
});

describe('helpers', () => {
  it('tells auth_required from other errors', () => {
    expect(isAuthRequired(authError())).toBe(true);
    expect(isAuthRequired({ code: 'failed', message: 'x' })).toBe(false);
    expect(isAuthRequired('auth_required')).toBe(false);
    expect(isAuthRequired(null)).toBe(false);
  });

  it('sends credentials only when typed', () => {
    expect(credentialArgs(null)).toEqual({ username: null, token: null });
    expect(credentialArgs({ username: 'ann', token: 't' })).toEqual({ username: 'ann', token: 't' });
  });
});
