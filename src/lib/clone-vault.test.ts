import { describe, expect, it, vi } from 'vitest';
import {
  cloneFolderName,
  cloneNotice,
  cloneUrlWarning,
  cloneVault,
  defaultCloneName,
  folderName,
  formatBytes,
  formProblem,
  joinPath,
  mergeProgress,
  percent,
  progressText,
  repoName,
  type CloneAnswer,
  type CloneProgress,
  type Invoke,
} from './clone-vault';

describe('repoName', () => {
  it('takes the last path segment without .git', () => {
    expect(repoName('https://forge.example/u/notes.git')).toBe('notes');
    expect(repoName('https://forge.example/u/notes/')).toBe('notes');
    expect(repoName('/srv/git/vault-137.git')).toBe('vault-137');
    expect(repoName('')).toBe('');
  });
});

// Spec `vault-folder-name`, "Folder name of a clone" and "Warning for a
// repository without the suffix".
describe('clone folder names', () => {
  it('drops .git and .cerbo from the repository name', () => {
    expect(repoName('https://forge.example/u/braindump.cerbo.git')).toBe('braindump');
    expect(cloneFolderName('https://forge.example/u/braindump.cerbo.git')).toBe('braindump.cerbo');
    expect(cloneFolderName('https://forge.example/u/braindump.git')).toBe('braindump.cerbo');
    expect(cloneFolderName('https://forge.example/u/braindump.git', 'My Notes')).toBe('my-notes.cerbo');
    expect(folderName('/home/ann/notes.cerbo')).toBe('notes');
  });

  it('warns about a repository not named <slug>.cerbo.git', () => {
    expect(cloneUrlWarning('https://forge.example/u/braindump.git')).toContain('braindump.cerbo.git');
    expect(cloneUrlWarning('https://forge.example/u/braindump.cerbo.git')).toBeNull();
    expect(cloneUrlWarning('/srv/git/braindump.cerbo')).toBeNull();
    expect(cloneUrlWarning('')).toBeNull();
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

/** A channel stand-in: Tauri's own needs the webview. */
const channel = { fake: 'channel' };
const fakeChannel = () => channel;

describe('cloneVault', () => {
  it('sends an empty path for a clone into storage', async () => {
    const invoke = vi.fn().mockResolvedValue({ status: 'emptyRepository' });
    await cloneVault(invoke as unknown as Invoke, { url: 'https://forge.example/u/notes.git' }, undefined, fakeChannel);
    expect(invoke.mock.calls[0][1]).toMatchObject({ path: '' });
  });

  it('sends the request and empty credentials as null', async () => {
    const invoke = vi.fn().mockResolvedValue({ status: 'emptyRepository' });
    const answer = await cloneVault(invoke as unknown as Invoke, { url: ' https://forge.example/u/notes.git ', path: '/home/ann/notes ' }, undefined, fakeChannel);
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
      onProgress: channel,
    });
  });

  it('hands the progress callback to the channel', async () => {
    const invoke = vi.fn().mockResolvedValue({ status: 'emptyRepository' });
    const seen: CloneProgress[] = [];
    let deliver: (p: CloneProgress) => void = () => {};
    await cloneVault(invoke as unknown as Invoke, { url: 'https://forge.example/u/notes.git' }, (p) => seen.push(p), (f) => {
      deliver = f;
      return channel;
    });
    deliver({ stage: 'connecting', done: 0, total: null, bytes: null });
    expect(seen).toEqual([{ stage: 'connecting', done: 0, total: null, bytes: null }]);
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
    }, undefined, fakeChannel);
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

describe('clone progress', () => {
  const receiving = (done: number, bytes = 0): CloneProgress => ({ stage: 'receiving', done, total: 1370, bytes });

  it('shows a bar with counts and bytes once the total is known', () => {
    expect(percent(receiving(137))).toBe(10);
    expect(progressText(receiving(137, 137 * 1024))).toBe('137 / 1370 objects · 137.0 KiB');
    expect(progressText({ stage: 'downloading', done: 3, total: 12, bytes: null })).toBe('3 / 12');
    expect(progressText({ stage: 'checking_out', done: 137, total: 137, bytes: null })).toBe('137 / 137 files');
  });

  it('is a spinner before the total is known', () => {
    const connecting: CloneProgress = { stage: 'connecting', done: 0, total: null, bytes: null };
    expect(percent(connecting)).toBeNull();
    expect(progressText(connecting)).toBe('');
    expect(percent({ ...connecting, stage: 'checking_out', total: 0 })).toBeNull();
  });

  it('never goes back within a stage, and starts over on the next one', () => {
    const shown = mergeProgress(mergeProgress(null, receiving(500, 2048)), receiving(137, 4096));
    expect(shown.done).toBe(500);
    expect(shown.bytes).toBe(4096);
    expect(mergeProgress(shown, { stage: 'resolving', done: 1, total: 10, bytes: null }).done).toBe(1);
  });

  it('clamps a count above its total', () => {
    expect(percent({ stage: 'downloading', done: 13, total: 12, bytes: null })).toBe(100);
  });

  it('formats bytes in binary units', () => {
    expect(formatBytes(137)).toBe('137 B');
    expect(formatBytes(1370)).toBe('1.3 KiB');
    expect(formatBytes(137 * 1024 * 1024)).toBe('137.0 MiB');
  });
});
