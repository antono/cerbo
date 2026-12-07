import { describe, expect, it } from 'vitest';
import { forgetHost, hostLabel, loadOverview, logoutMessage, overviewNote, type CredentialsOverview, type Invoke } from './git-credentials';

const overview: CredentialsOverview = {
  available: true,
  error: null,
  hosts: [
    { host: 'https://forge.example', vaults: ['Notes', 'Work'], stored: true },
    { host: 'https://other.example', vaults: ['Other'], stored: false },
  ],
};

function fakeInvoke(answers: Record<string, unknown>, calls: { command: string; args?: Record<string, unknown> }[]): Invoke {
  return async <T>(command: string, args?: Record<string, unknown>) => {
    calls.push({ command, args });
    return answers[command] as T;
  };
}

describe('git credentials settings', () => {
  it('loads the overview from the desktop layer', async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    expect(await loadOverview(fakeInvoke({ git_credentials_overview: overview }, calls))).toEqual(overview);
    expect(calls).toEqual([{ command: 'git_credentials_overview', args: undefined }]);
  });

  it('forgets a host and marks it as not stored', async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const invoke = fakeInvoke({ git_logout: { host: 'https://forge.example', removed: true } }, calls);
    const { overview: next, report } = await forgetHost(invoke, overview, 'forge.example');
    expect(calls).toEqual([{ command: 'git_logout', args: { host: 'forge.example' } }]);
    expect(next.hosts.map((h) => h.stored)).toEqual([false, false]);
    expect(logoutMessage(report)).toBe('Forgot the credentials for forge.example. The next push or fetch asks again.');
    expect(logoutMessage({ host: 'https://x.example', removed: false })).toBe('No credentials were stored for x.example.');
  });

  it('says when nothing can be remembered', () => {
    expect(overviewNote(overview)).toBeNull();
    expect(overviewNote({ available: false, error: 'no Secret Service', hosts: [] })).toContain('not remembered');
    expect(overviewNote({ available: true, error: null, hosts: [] })).toBe('No vault has a remote yet.');
    expect(hostLabel('https://forge.example:8443')).toBe('forge.example:8443');
  });
});
