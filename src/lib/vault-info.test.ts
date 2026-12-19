import { describe, expect, it } from 'vitest';
import {
  sizeSegments,
  shareText,
  aboutText,
  canConfirmSetup,
  daemonText,
  diffLines,
  diffStat,
  entryRename,
  entryWho,
  formatBytes,
  gitSetupAction,
  originRemote,
  remoteInput,
  setupConfirmText,
  syncAfterSetup,
  typeRows,
  versionLine,
  whenText,
  type AboutInfo,
  type LogEntry,
  type VaultStats,
} from './vault-info';

const ABOUT: AboutInfo = {
  name: 'Cerbo',
  version: '0.1.0',
  gitRev: '1ef7acb',
  gitDate: '2026-12-07T10:00:00Z',
  profile: 'release',
  os: 'linux',
  arch: 'x86_64',
  tauriVersion: '2.12.5',
  webviewVersion: '2.48.0',
  protocol: 14,
  daemon: { state: 'connected', daemon_version: '0.1.0' },
  configDir: '/home/u/.config/cerbo',
  cacheDir: '/home/u/.cache/cerbo',
  storageDir: '/home/u/.local/share/cerbo/vaults',
  license: 'LGPL-3.0-or-later',
};

const UUID = '00000000-0000-4000-8000-000000000137';

function entry(over: Partial<LogEntry> = {}): LogEntry {
  return {
    commit: 'abc',
    author: 'Anna',
    email: 'anna@example.com',
    time: 1_000_000,
    date: '',
    subject: 's',
    trailers: { objects: [{ uuid: UUID, title: 'Page', changes: ['edited'] }] },
    ...over,
  };
}

describe('about', () => {
  it('shows the commit and a debug build in the version line', () => {
    expect(versionLine(ABOUT)).toBe('0.1.0');
    expect(versionLine({ ...ABOUT, version: '0.1.0+137.g1ef7acb' })).toBe('0.1.0+137.g1ef7acb');
    expect(versionLine({ ...ABOUT, profile: 'debug' })).toBe('0.1.0 (debug)');
  });

  it('describes the daemon', () => {
    expect(daemonText(ABOUT.daemon)).toBe('connected, 0.1.0');
    expect(daemonText({ state: 'unavailable', message: 'no socket' })).toBe('unavailable: no socket');
    expect(daemonText({ state: 'connecting' })).toBe('connecting…');
  });

  it('copies every row as text', () => {
    const text = aboutText(ABOUT);
    expect(text.split('\n')[0]).toBe('Cerbo 0.1.0');
    expect(text).toContain('Commit: 1ef7acb');
    expect(text).toContain('Commit date: 2026-12-07');
    expect(text).toContain('Platform: linux x86_64');
    // Spec `vault-storage`, "Show a vault's folder": the storage folder is shown.
    expect(text).toContain('Vault storage: /home/u/.local/share/cerbo/vaults');
    expect(aboutText({ ...ABOUT, storageDir: null })).toContain('Vault storage: unknown');
  });
});

describe('vault info', () => {
  it('formats sizes', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(137)).toBe('137 B');
    expect(formatBytes(1536)).toBe('1.5 KB');
    expect(formatBytes(137 * 1024 * 1024)).toBe('137 MB');
  });

  it('lists known types first and leaves empty ones out', () => {
    expect(typeRows({ Attachment: 2, Product: 137, View: 0, Custom: 1 })).toEqual([
      ['Pages', 137],
      ['Attachments', 2],
      ['Custom', 1],
    ]);
  });
});

describe('history', () => {
  it('names the author and the agents', () => {
    expect(entryWho(entry(), UUID)).toBe('Anna');
    const withAgent = entry({ trailers: { objects: [{ uuid: UUID, title: 'Page', changes: [], agents: ['claude'] }] } });
    expect(entryWho(withAgent, UUID)).toBe('Anna with agent claude');
    const coAuthored = entry({ trailers: { objects: [], co_authors: ['Cerbo agent codex <codex@agents.cerbo.invalid>'] } });
    expect(entryWho(coAuthored, UUID)).toBe('Anna with agent codex');
    expect(entryWho(entry({ author: 'claude', email: 'claude@agents.cerbo.invalid' }), UUID)).toBe('agent claude');
  });

  it('shows a rename', () => {
    const renamed = entry({ trailers: { objects: [{ uuid: UUID, title: 'New', previous_title: 'Old', changes: ['renamed'] }] } });
    expect(entryRename(renamed, UUID)).toBe('Old → New');
    expect(entryRename(entry(), UUID)).toBeNull();
  });

  it('says when, relative to now', () => {
    const now = 1_000_000 * 1000;
    expect(whenText(1_000_000, now)).toBe('just now');
    expect(whenText(1_000_000 - 300, now)).toBe('5 min ago');
    expect(whenText(1_000_000 - 3 * 3600, now)).toBe('3 h ago');
    expect(whenText(1_000_000 - 30 * 3600, now)).toBe('yesterday');
    expect(whenText(137 * 86400, (137 + 30) * 86400 * 1000)).toBe('1970-05-18');
  });

  it('splits a diff into kinds and counts lines', () => {
    const diff = '@@ -1,2 +1,2 @@\n line\n-old\n+new\n+more\n\\ No newline at end of file\n';
    expect(diffLines(diff).map((l) => l.kind)).toEqual(['hunk', 'ctx', 'del', 'add', 'add']);
    expect(diffStat(diff)).toEqual({ added: 2, removed: 1 });
  });
});

describe('git setup in Vault info', () => {
  const git = (remotes: { name: string; url: string }[]): VaultStats['git'] => ({
    branch: 'main',
    remotes,
    commitCount: 137,
    firstCommit: null,
    lastCommit: null,
    gitDir: '/v/.git',
    submodule: false,
  });
  const ORIGIN = { name: 'origin', url: 'https://forge.example/u/notes.git' };

  it('offers Enable git, Add remote or Change by the repository', () => {
    expect(gitSetupAction(null)).toBe('enable');
    expect(gitSetupAction(git([]))).toBe('add');
    expect(gitSetupAction(git([{ name: 'backup', url: 'https://b.example/n.git' }]))).toBe('add');
    expect(gitSetupAction(git([ORIGIN]))).toBe('change');
    expect(originRemote(git([{ name: 'backup', url: 'x' }, ORIGIN]))).toEqual(ORIGIN);
    expect(originRemote(null)).toBeNull();
  });

  it('reads the URL field', () => {
    expect(remoteInput('  ')).toBeNull();
    expect(remoteInput(' https://forge.example/u/notes.git ')).toBe('https://forge.example/u/notes.git');
    expect(canConfirmSetup('enable', '')).toBe(true);
    expect(canConfirmSetup('add', ' ')).toBe(false);
    expect(canConfirmSetup('change', 'https://forge.example/u/notes.git')).toBe(true);
    expect(setupConfirmText('enable')).toBe('Enable git');
    expect(setupConfirmText('add')).toBe('Add remote');
    expect(setupConfirmText('change')).toBe('Change remote');
  });

  it('syncs only after a remote was set or changed', () => {
    expect(syncAfterSetup('enable', { branch: 'main', commit: 'abc', remote: false })).toBe(false);
    expect(syncAfterSetup('enable', { branch: 'main', commit: 'abc', remote: true })).toBe(true);
    expect(syncAfterSetup('add', { remote: ORIGIN.url, changed: true })).toBe(true);
    expect(syncAfterSetup('change', { remote: ORIGIN.url, changed: false })).toBe(false);
  });
});

describe('sizeSegments', () => {
  const KB = 1024;
  const disk = {
    total: 20_000 * KB,
    objects: 10_237 * KB,
    trash: 0,
    git: 9_000 * KB,
    files: 137,
    pages: 137 * KB,
    metadata: 50 * KB,
    structured: 50 * KB,
    attachments: 10_000 * KB,
    lfs: 6_000 * KB,
  };

  it('splits the vault by kind, empty parts left out', () => {
    const segs = sizeSegments(disk, { submodule: false });
    expect(segs.map((s) => s.id)).toEqual(['pages', 'metadata', 'structured', 'attachments', 'git', 'lfs', 'other']);
    expect(segs.find((s) => s.id === 'lfs')!.bytes).toBe(6_000 * KB);
    expect(segs.find((s) => s.id === 'git')!.bytes).toBe(3_000 * KB);
    expect(segs.find((s) => s.id === 'other')!.bytes).toBe(763 * KB);
    expect(segs.reduce((a, s) => a + s.share, 0)).toBeCloseTo(1);
    // Attachments dominate (spec scenario "Attachments dominate").
    expect(Math.max(...segs.map((s) => s.share))).toBe(segs.find((s) => s.id === 'attachments')!.share);
  });

  it("counts a submodule's git directory outside the total", () => {
    const segs = sizeSegments({ ...disk, total: 11_000 * KB }, { submodule: true });
    expect(segs.find((s) => s.id === 'other')!.bytes).toBe(763 * KB);
    expect(segs.find((s) => s.id === 'git')!.bytes).toBe(3_000 * KB);
  });

  it('without git, shows no git parts', () => {
    const segs = sizeSegments({ ...disk, git: 0, lfs: 0, total: 11_000 * KB }, null);
    expect(segs.some((s) => s.id === 'git' || s.id === 'lfs')).toBe(false);
  });

  it('an answer without the split shows the objects folder as one part', () => {
    const segs = sizeSegments({ total: 2048, objects: 1024, trash: 0, git: 0, files: 2 }, null);
    expect(segs.map((s) => [s.id, s.bytes])).toEqual([
      ['attachments', 1024],
      ['other', 1024],
    ]);
  });

  it('shareText', () => {
    expect(shareText(0.004)).toBe('<1%');
    expect(shareText(0.637)).toBe('64%');
  });
});
