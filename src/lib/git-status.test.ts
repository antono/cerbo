import { describe, expect, it } from 'vitest';
import { changeCount, changesText, errorText, fetchedAgo, gitDialogMode, gitStatusLine, indicatorView, type GitStatus } from './git-status';

// Change `add-vault-git`, task 9.1: the git status indicator shows the
// changes to commit, ahead/behind against `origin` as last fetched, and the
// time of the last successful fetch (spec `vault-git` "Offline").

const NOW = Date.parse('2026-12-06T12:00:00Z');

function status(over: Partial<GitStatus> = {}): GitStatus {
  return {
    branch: 'main',
    clean: true,
    objects: [],
    files: [],
    other_files: [],
    has_remote: true,
    ahead: 0,
    behind: 0,
    last_fetch: '2026-12-06T11:55:00Z',
    ...over,
  };
}

describe('git status indicator', () => {
  it('counts changed objects and vault files, never other files', () => {
    const s = status({
      clean: false,
      objects: [{ uuid: 'a' }, { uuid: 'b' }],
      files: [{ path: 'cerbo.toml' }],
      other_files: [{ path: 'notes.txt' }],
    });
    expect(changeCount(s)).toBe(3);
    expect(changesText(0)).toBe('No changes');
    expect(changesText(1)).toBe('1 change');
    expect(changesText(137)).toBe('137 changes');
  });

  it('says when the last fetch was', () => {
    expect(fetchedAgo(null, NOW)).toBe('never');
    expect(fetchedAgo('not a time', NOW)).toBe('never');
    expect(fetchedAgo('2026-12-06T11:59:30Z', NOW)).toBe('just now');
    expect(fetchedAgo('2026-12-06T11:55:00Z', NOW)).toBe('5 min ago');
    expect(fetchedAgo('2026-12-06T09:00:00Z', NOW)).toBe('3 h ago');
    expect(fetchedAgo('2026-12-05T11:00:00Z', NOW)).toBe('1 day ago');
    expect(fetchedAgo('2026-07-22T12:00:00Z', NOW)).toBe('137 days ago');
  });

  it('shows ahead and behind and the fetch time', () => {
    const view = indicatorView(status({ clean: false, objects: [{ uuid: 'a' }], ahead: 2, behind: 3 }), NOW);
    expect(view.count).toBe(1);
    expect(view.ahead).toBe('↑2');
    expect(view.behind).toBe('↓3');
    expect(view.pending).toBe(true);
    expect(view.title).toBe('Git: 1 change to commit, on main, 2 to push, 3 to pull, last fetch 5 min ago');
  });

  it('an offline vault keeps the time of its last successful fetch', () => {
    const view = indicatorView(status({ last_fetch: '2026-12-06T09:00:00Z' }), NOW);
    expect(view.pending).toBe(false);
    expect(view.title).toContain('last fetch 3 h ago');
    expect(view.title).toContain('up to date with the remote');
  });

  it('a vault without a remote shows no fetch time', () => {
    const view = indicatorView(status({ has_remote: false, ahead: null, behind: null, last_fetch: null }), NOW);
    expect(view.ahead).toBeNull();
    expect(view.behind).toBeNull();
    expect(view.pending).toBe(false);
    expect(view.title).toBe('Git: no changes to commit, on main, no remote');
  });

  it('a branch not pushed yet says so', () => {
    const view = indicatorView(status({ ahead: null, behind: null, last_fetch: null }), NOW);
    expect(view.title).toContain('not on the remote yet');
    expect(view.pending).toBe(true);
  });

  it('reads the message of a failed command', () => {
    expect(errorText({ code: 'failed', message: 'no daemon' })).toBe('no daemon');
    expect(errorText('plain')).toBe('plain');
  });
});

describe('Commit & sync dialog', () => {
  it('commits then syncs with changes and a remote', () => {
    expect(gitDialogMode(status(), true)).toBe('commit-sync');
  });

  it('only commits without a remote, only syncs without changes', () => {
    expect(gitDialogMode(status({ has_remote: false }), true)).toBe('commit');
    expect(gitDialogMode(status({ behind: 3 }), false)).toBe('sync');
    expect(gitDialogMode(status({ has_remote: false }), false)).toBe('none');
    expect(gitDialogMode(null, false)).toBe('none');
  });

  it('says where the branch stands', () => {
    expect(gitStatusLine(status({ ahead: 2, behind: 3 }), NOW)).toBe('main · ↑2 ↓3 · fetched 5 min ago');
    expect(gitStatusLine(status({ behind: 3 }), NOW)).toBe('main · ↓3 · fetched 5 min ago');
    expect(gitStatusLine(status(), NOW)).toBe('main · up to date · fetched 5 min ago');
    expect(gitStatusLine(status({ has_remote: false }), NOW)).toBe('main · no remote');
  });
});
