import { beforeEach, describe, expect, it, vi } from 'vitest';

// Without git config (a phone) commits fail with "no commit identity is
// set", so the app asks for a name and email before it commits.
const state = vi.hoisted(() => ({ app: { showGitIdentity: false } }));
vi.mock('./stores.svelte', () => ({ app: state.app }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const { answerIdentity, ensureGitIdentity, identityState } = await import('./git-identity.svelte');

const identity = (value: unknown) => vi.fn(async () => value) as unknown as <T>(cmd: string) => Promise<T>;

describe('ensureGitIdentity', () => {
  beforeEach(() => {
    state.app.showGitIdentity = false;
  });

  it('goes ahead without asking when commits have an identity', async () => {
    expect(await ensureGitIdentity('commit', identity({ name: 'Ada', email: 'ada@example.com' }))).toBe(true);
    expect(state.app.showGitIdentity).toBe(false);
  });

  it('asks when none is set and waits for the answer', async () => {
    const saved = ensureGitIdentity('sync', identity(null));
    await vi.waitFor(() => expect(state.app.showGitIdentity).toBe(true));
    expect(identityState.action).toBe('sync');
    answerIdentity(true);
    expect(await saved).toBe(true);
    expect(state.app.showGitIdentity).toBe(false);

    const cancelled = ensureGitIdentity('commit', identity(null));
    await vi.waitFor(() => expect(state.app.showGitIdentity).toBe(true));
    answerIdentity(false);
    expect(await cancelled).toBe(false);
  });

  it('lets the operation report its own error when the lookup fails', async () => {
    const failing = vi.fn(async () => {
      throw new Error('no app');
    }) as unknown as <T>(cmd: string) => Promise<T>;
    expect(await ensureGitIdentity('commit', failing)).toBe(true);
    expect(state.app.showGitIdentity).toBe(false);
  });
});
