import { describe, expect, it, vi } from 'vitest';
import { cloneNotice, cloneVault, defaultCloneName, folderName, formProblem, joinPath, repoName, type CloneAnswer, type Invoke } from './clone-vault';

describe('repoName', () => {
  it('takes the last path segment without .git', () => {
    expect(repoName('https://forge.example/u/notes.git')).toBe('notes');
    expect(repoName('https://forge.example/u/notes/')).toBe('notes');
    expect(repoName('/srv/git/vault-137.git')).toBe('vault-137');
    expect(repoName('')).toBe('');
  });
});

describe('folderName and joinPath', () => {
  it('names a vault after its folder', () => {
    expect(folderName('/home/ann/notes/')).toBe('notes');
    expect(folderName('C:\\Users\\ann\\notes')).toBe('notes');
    expect(folderName('')).toBe('');
  });

  it('joins a picked folder and the repository name', () => {
    expect(joinPath('/home/ann/', 'notes')).toBe('/home/ann/notes');
    expect(joinPath('C:\\Users\\ann', 'notes')).toBe('C:\\Users\\ann\\notes');
    expect(joinPath('/home/ann', '')).toBe('/home/ann');
  });
});

describe('formProblem', () => {
  it('wants a URL; the folder is optional (the vault storage)', () => {
    expect(formProblem('')).toMatch(/URL/);
    expect(formProblem('https://forge.example/u/notes.git')).toBeNull();
    expect(formProblem('/srv/git/notes.git')).toBeNull();
  });

  it('takes SSH on the desktop and refuses it on a phone (change add-ssh-remotes)', () => {
    expect(formProblem('git@forge.example:u/notes.git', true)).toBeNull();
    expect(formProblem('ssh://git@forge.example:2222/u/notes.git', true)).toBeNull();
    expect(formProblem('git@forge.example:u/notes.git', false)).toMatch(/desktop-only/);
    expect(formProblem('ssh://forge.example/u/notes.git', false)).toMatch(/desktop-only/);
    const problem = formProblem('ssh://git:pw137@forge.example/u/notes.git', true);
    expect(problem).toMatch(/password/);
    expect(problem).not.toContain('pw137');
  });

  it('refuses credentials in an https URL without echoing them', () => {
    const problem = formProblem('https://ann:tok137@forge.example/u/notes.git');
    expect(problem).toMatch(/token/);
    expect(problem).not.toContain('tok137');
  });
});

describe('defaultCloneName', () => {
  it('names a clone into storage from the URL, else from the folder', () => {
    // Spec `vault-storage`, "Clone without a path": registered as `braindump`.
    expect(defaultCloneName('https://forge.example/antono/braindump.git', '')).toBe('braindump');
    expect(defaultCloneName('https://forge.example/antono/braindump.git', '  ')).toBe('braindump');
    expect(defaultCloneName('https://forge.example/antono/braindump.git', '/home/ann/notes-137')).toBe('notes-137');
  });
});

describe('cloneVault', () => {
  it('sends an empty path for a clone into storage', async () => {
    const invoke = vi.fn().mockResolvedValue({ status: 'emptyRepository' });
    await cloneVault(invoke as unknown as Invoke, { url: 'https://forge.example/u/notes.git' });
    expect(invoke.mock.calls[0][1]).toMatchObject({ path: '' });
  });

  it('sends the request and empty credentials as null', async () => {
    const invoke = vi.fn().mockResolvedValue({ status: 'emptyRepository' });
    const answer = await cloneVault(invoke as unknown as Invoke, { url: ' https://forge.example/u/notes.git ', path: '/home/ann/notes ' });
    expect(answer).toEqual({ status: 'emptyRepository' });
    expect(invoke).toHaveBeenCalledWith('vault_clone', {
      url: 'https://forge.example/u/notes.git',
      path: '/home/ann/notes',
      name: null,
      initEmpty: false,
      username: null,
      token: null,
      passphrase: null,
      trustHost: null,
    });
  });

  it('passes the confirmation and the typed credentials', async () => {
    const invoke = vi.fn().mockResolvedValue({ status: 'authRequired', message: 'm', rejected: true });
    await cloneVault(invoke as unknown as Invoke, {
      url: 'https://forge.example/u/notes.git',
      path: '/n',
      name: 'Notes',
      initEmpty: true,
      username: ' ann ',
      token: 'tok137',
    });
    expect(invoke.mock.calls[0][1]).toMatchObject({ name: 'Notes', initEmpty: true, username: 'ann', token: 'tok137' });
  });
});

describe('cloneNotice', () => {
  const vault = { id: '137', name: 'Notes', path: '/n' };
  it('is quiet when everything arrived', () => {
    expect(cloneNotice({ status: 'cloned', vault, initialised: false, notDownloaded: [], notes: [] })).toBeNull();
    expect(cloneNotice({ status: 'oldLayout', vault } as CloneAnswer)).toBeNull();
  });

  it('says how many attachments are not downloaded, and the credential notes', () => {
    expect(cloneNotice({ status: 'cloned', vault, initialised: false, notDownloaded: ['a', 'b'], notes: [] })).toBe(
      '2 attachments were not downloaded; the next sync downloads them.',
    );
    expect(
      cloneNotice({ status: 'cloned', vault, initialised: false, notDownloaded: ['a'], notes: ['Not remembered.'] }),
    ).toBe('1 attachment was not downloaded; the next sync downloads it. Not remembered.');
  });
});
