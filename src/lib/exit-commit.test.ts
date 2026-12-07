import { beforeEach, describe, expect, it, vi } from 'vitest';

// Spec `application-lifecycle` "Secure Application Exit" (change
// `add-vault-git`, task 9.5): after the person confirms, pending saves are
// finished, then the open git-backed vault is committed with
// `Cerbo-Trigger: exit`, then the app exits. A failed commit stops the exit
// and says why, so the prompt can offer "Quit anyway" or "Cancel".
const calls: string[] = [];
let exitCommit: () => Promise<unknown> = async () => ({ committed: true });
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
    calls.push(args?.vaultId ? `invoke ${cmd} ${args.vaultId}` : `invoke ${cmd}`);
    if (cmd === 'git_exit_commit') return exitCommit();
    return undefined;
  }),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('@tauri-apps/api/path', () => ({ homeDir: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ destroy: vi.fn() }) }));

const { app, exitNow, onEditorLeave, quitApp } = await import('./stores.svelte');
const { EXIT_COMMIT_FAILED } = await import('./window-chrome');

describe('commit at exit', () => {
  beforeEach(() => {
    calls.length = 0;
    app.activeVaultId = 'vault-137';
    exitCommit = async () => ({ committed: true });
  });

  it('saves the open page, commits the vault, then exits', async () => {
    const stop = onEditorLeave(async () => {
      calls.push('saved');
    });
    const outcome = await quitApp();
    expect(outcome).toEqual({ ok: true, committed: true });
    expect(calls).toEqual(['saved', 'invoke ui_settings_save', 'invoke git_exit_commit vault-137', 'invoke app_exit']);
    stop();
  });

  it('exits when there was nothing to commit', async () => {
    exitCommit = async () => ({ committed: false });
    expect(await quitApp()).toEqual({ ok: true, committed: false });
    expect(calls).toContain('invoke app_exit');
  });

  it('does not exit when the commit fails, and says why', async () => {
    exitCommit = async () => {
      throw { code: 'failed', message: 'no commit identity is set; set one with: git config --global user.name' };
    };
    const outcome = await quitApp();
    expect(outcome).toEqual({ ok: false, message: 'no commit identity is set; set one with: git config --global user.name', uncertain: false });
    expect(calls).not.toContain('invoke app_exit');
    // "Quit anyway" exits without another commit.
    calls.length = 0;
    await exitNow();
    expect(calls).toEqual(['invoke app_exit']);
  });

  it('commits nothing without an open vault', async () => {
    app.activeVaultId = null;
    await quitApp();
    expect(calls.some((c) => c.startsWith('invoke git_exit_commit'))).toBe(false);
    expect(calls).toContain('invoke app_exit');
  });

  it('words the failure with Quit anyway', () => {
    expect(EXIT_COMMIT_FAILED.confirmLabel).toBe('Quit anyway');
    expect(EXIT_COMMIT_FAILED.message('the commit did not finish within 10 seconds.')).toBe(
      'Cerbo could not commit the vault’s changes: the commit did not finish within 10 seconds. They stay uncommitted in the vault.',
    );
    // No answer in time: never claimed to be uncommitted.
    const unsure = EXIT_COMMIT_FAILED.message('the commit did not finish within 10 seconds and may still complete', true);
    expect(unsure).toContain('could not confirm');
    expect(unsure).not.toContain('stay uncommitted');
  });
});
