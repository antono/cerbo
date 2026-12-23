import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot, sessionVaultDir, writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';
import { INDEX_UUID, editIndex, git, setCerboIdentity, startClean, waitForChanges } from './vault-git-helpers.ts';

// Change `add-vault-git`, tasks 9.3 and 9.4: spec `vault-git` "Notify about
// remote changes" (one in-app notification per new remote head, with the
// count, the subjects and Sync), "Manual sync" (fast-forward, merge and push,
// refused with uncommitted changes) and "Conflicts stop sync" (the conflict
// list: take ours / take theirs / edit / ask agent, and abort). `origin` is a
// local bare repository, and "the laptop" another clone of it; the session's
// daemon fetches every second (`CERBO_TEST_FETCH_INTERVAL_MS`). No network.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const noticeCount = () => byTestId('remote-notice-count');
const outcome = () => byTestId('sync-outcome');
const conflicts = () => byTestId('conflicts-dialog');

const PAGE = `vault/${INDEX_UUID}/page.md`;

const laptopDir = () => join(sessionRoot(), 'laptop');
const bareDir = () => join(sessionRoot(), 'srv', 'notes.git');

function laptopGit(...args: string[]): string {
  return execFileSync('git', ['-C', laptopDir(), '-c', 'user.name=Laptop', '-c', 'user.email=laptop@example.com', ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

/** Append `line` to `rel` on the laptop, commit it as `subject` and push. */
function pushFromLaptop(rel: string, line: string, subject: string): string {
  laptopGit('pull', '--quiet', '--ff-only', 'origin', 'main');
  appendFileSync(join(laptopDir(), rel), `\n${line}\n`);
  laptopGit('commit', '--quiet', '--all', `--message=${subject}`);
  laptopGit('push', '--quiet', 'origin', 'main');
  return laptopGit('rev-parse', 'HEAD').trim();
}

function remoteHead(): string {
  return execFileSync('git', ['--git-dir', bareDir(), 'rev-parse', 'refs/heads/main'], { encoding: 'utf8' }).trim();
}

const head = () => git('rev-parse', 'HEAD').trim();
const pageOnDisk = () => readFileSync(join(sessionVaultDir(), PAGE), 'utf8');

/** Commit a change to the Index page with the git program, as another tool would. */
function commitIndexLocally(line: string, subject: string): void {
  editIndex(line);
  git('commit', '--quiet', '--all', `--message=${subject}`);
}

/**
 * Commit what the app itself changed meanwhile (opening the Index page can
 * rewrite its `meta.ttl` with a new `dateModified`), so a sync is not refused
 * for changes the spec did not make.
 */
function commitLeftovers(): void {
  if (git('status', '--porcelain').trim()) {
    git('add', '--all');
    git('commit', '--quiet', '--message=app changes');
  }
}

/** Wait for the notice of new remote commits to say `count`. */
async function waitForNotice(count: number): Promise<void> {
  await browser.waitUntil(async () => (await noticeCount().isExisting()) && (await noticeCount().getAttribute('data-count')) === String(count), {
    timeout: 20_000,
    interval: 300,
    timeoutMsg: `no notice of ${count} new commits`,
  });
}

async function waitForOutcome(kind: string): Promise<string> {
  try {
    await browser.waitUntil(async () => (await outcome().isExisting()) && (await outcome().getAttribute('data-kind')) === kind, {
      timeout: 30_000,
      interval: 300,
    });
  } catch {
    const seen = await browser.execute(() => document.querySelector('[data-testid="remote-notice"]')?.textContent ?? 'no notice');
    throw new Error(`the sync never ended with ${kind}: ${seen}`);
  }
  return outcome().getText();
}

/** Close every notice card. */
async function dismissNotices(): Promise<void> {
  while (await byTestId('remote-later').isExisting()) {
    await byTestId('remote-later').click();
  }
}

/** Run "Sync with remote" from command mode. */
async function syncFromCommandMode(): Promise<void> {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue('>sync with remote');
  await browser.waitUntil(
    async () =>
      (await browser.execute(() => document.querySelector('.search-modal .command-item.selected')?.getAttribute('data-action'))) === 'git.sync',
    { timeout: 10_000, timeoutMsg: 'Sync with remote was not offered' },
  );
  await browser.keys('Enter');
}

/** Both sides end the Index page differently, so a sync stops on a text conflict. */
async function makeTextConflict(tag: string): Promise<{ before: string; local: string; laptop: string }> {
  pushFromLaptop(PAGE, `laptop ending ${tag}`, `Laptop ending ${tag}`);
  commitLeftovers();
  commitIndexLocally(`desktop ending ${tag}`, `Desktop ending ${tag}`);
  await waitForChanges(0);
  await waitForNotice(1);
  return {
    before: head(),
    local: pageOnDisk(),
    laptop: readFileSync(join(laptopDir(), PAGE), 'utf8'),
  };
}

async function waitForConflictList(): Promise<void> {
  await conflicts().waitForDisplayed({ timeout: 30_000 });
  await browser.waitUntil(async () => (await conflicts().getAttribute('data-open')) === '1', {
    timeout: 15_000,
    timeoutMsg: 'the conflict list never showed the conflict',
  });
  const item = byTestId('conflict');
  await expect(item).toHaveAttribute('data-object', INDEX_UUID);
  await expect(item).toHaveAttribute('data-kind', 'text');
  await expect(byTestId('conflict-title')).toHaveText('Index');
  await expect(byTestId('conflict-kind')).toHaveText('Text conflict');
}

/** The sync went on after the last resolve: merged, pushed, and the list closed. */
async function expectMergedAndPushed(): Promise<void> {
  await conflicts().waitForExist({ reverse: true, timeout: 30_000 });
  expect(await waitForOutcome('done')).toContain('merged and pushed');
  expect(remoteHead()).toBe(head());
  expect(git('rev-list', '--parents', '-n', '1', 'HEAD').trim().split(' ')).toHaveLength(3);
  expect(git('status', '--porcelain').trim()).toBe('');
  await dismissNotices();
}

describe('remote changes and sync conflicts', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
    // Let the app finish what it writes after opening the vault.
    await browser.pause(3_000);
    commitLeftovers();
    mkdirSync(join(sessionRoot(), 'srv'), { recursive: true });
    execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch=main', bareDir()]);
    git('remote', 'add', 'origin', bareDir());
    git('push', '--quiet', '-u', 'origin', 'main');
    execFileSync('git', ['clone', '--quiet', bareDir(), laptopDir()]);
  });

  it('announces new remote commits with their subjects and syncs them on request', async () => {
    pushFromLaptop(PAGE, 'day one', 'Plan day one');
    pushFromLaptop(PAGE, 'day two', 'Plan day two');
    const laptopHead = pushFromLaptop(PAGE, 'day three', 'Plan day three');
    await waitForNotice(3);
    const subjects = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="remote-notice-subjects"] li')).map((li) => li.textContent?.trim()),
    );
    expect(subjects).toEqual(['Plan day three', 'Plan day two', 'Plan day one']);
    // Fetching changed nothing locally.
    expect(pageOnDisk()).not.toContain('day one');

    await byTestId('remote-sync').click();
    expect(await waitForOutcome('done')).toBe('Synced: 3 new commits pulled.');
    expect(head()).toBe(laptopHead);
    expect(pageOnDisk()).toContain('day three');
    await expect(noticeCount()).not.toExist();
    await dismissNotices();
  });

  it('does not announce the same remote head again', async () => {
    const laptopHead = pushFromLaptop(PAGE, 'day four', 'Plan day four');
    await waitForNotice(1);
    commitLeftovers();
    await byTestId('remote-later').click();
    await expect(noticeCount()).not.toExist();
    // Several fetches find the same head: no new notification.
    await browser.pause(4_000);
    await expect(noticeCount()).not.toExist();

    await syncFromCommandMode();
    expect(await waitForOutcome('done')).toBe('Synced: 1 new commit pulled.');
    expect(head()).toBe(laptopHead);
    await dismissNotices();
  });

  it('pushes local commits from the git indicator, on the desktop and on a phone', async () => {
    const gitIcon = byTestId('git-status');
    // No separate Sync button (change `slim-window-toolbar`).
    await expect(byTestId('git-sync')).not.toExist();
    for (const [size, setSize] of [
      ['desktop', asDesktop],
      ['phone', asPhone],
    ] as const) {
      await setSize();
      commitLeftovers();
      commitIndexLocally(`toolbar ${size} line`, `Toolbar sync from ${size}`);
      await waitForChanges(0);
      await browser.waitUntil(async () => (await gitIcon.getAttribute('data-ahead')) === '1', {
        timeout: 20_000,
        timeoutMsg: `the ${size} git indicator never showed a commit to push`,
      });
      expect(await gitIcon.getAttribute('title')).toContain('1 to push');
      await expectOnScreen('[data-testid="git-status"]');

      await gitIcon.click();
      const dialog = byTestId('commit-dialog');
      await dialog.waitForDisplayed({ timeout: 10_000 });
      await expect(dialog).toHaveAttribute('data-mode', 'sync');
      // WebKitWebDriver reports no rendered text here: read the DOM.
      expect(((await byTestId('commit-status').getProperty('textContent')) ?? '').toString()).toContain('↑1');
      await expectOnScreen('[data-testid="commit-sync"]');
      await byTestId('commit-sync').click();
      await dialog.waitForExist({ reverse: true, timeout: 10_000 });
      expect(await waitForOutcome('done')).toBe('Synced: local commits pushed.');
      expect(remoteHead()).toBe(head());
      await browser.waitUntil(async () => (await gitIcon.getAttribute('data-ahead')) === '0', {
        timeout: 20_000,
        timeoutMsg: `the ${size} git indicator still shows something to push`,
      });
      await dismissNotices();
    }
    await asDesktop();
  });

  it('sync with uncommitted changes opens Commit & sync, which commits, merges and pushes', async () => {
    writeAgentScript({ turns: [[{ do: 'text', text: 'Added the desktop line.' }]] });
    pushFromLaptop('README.md', 'Laptop note 137', 'Add laptop note');
    await waitForNotice(1);
    commitLeftovers();
    editIndex('desktop line');
    await waitForChanges(1);
    const before = head();

    // Sync from the notice: no "Commit first" detour, the dialog opens at once.
    await byTestId('remote-sync').click();
    const dialog = byTestId('commit-dialog');
    await dialog.waitForDisplayed({ timeout: 10_000 });
    expect(head()).toBe(before);
    await expect(byTestId('sync-commit-first')).not.toExist();
    await expect(dialog).toHaveAttribute('data-mode', 'commit-sync');
    await expect(byTestId('commit-sync-why')).toBeDisplayed();
    await expect(byTestId('commit-subject')).toHaveText('Edit Index');
    await byTestId('commit-sync').click();
    await dialog.waitForExist({ reverse: true, timeout: 15_000 });

    expect(await waitForOutcome('done')).toBe('Synced: 1 new commit merged and pushed.');
    await waitForChanges(0);
    expect(remoteHead()).toBe(head());
    expect(git('rev-list', '--parents', '-n', '1', 'HEAD').trim().split(' ')).toHaveLength(3);
    expect(readFileSync(join(sessionVaultDir(), 'README.md'), 'utf8')).toContain('Laptop note 137');
    expect(pageOnDisk()).toContain('desktop line');
    await dismissNotices();
  });

  it('stops on a text conflict without pushing, and abort puts the vault back', async () => {
    const { before, local, laptop } = await makeTextConflict('A');
    const pushed = remoteHead();
    await byTestId('remote-sync').click();
    await waitForConflictList();
    expect(await waitForOutcome('conflicts')).toBe('Sync stopped on 1 conflict');
    // Nothing committed or pushed.
    expect(head()).toBe(before);
    expect(remoteHead()).toBe(pushed);
    expect(remoteHead()).toBe(laptopGit('rev-parse', 'HEAD').trim());
    expect(pageOnDisk()).toContain('<<<<<<<');

    // The conflict as a diff (change `sync-conflict-review`): one disputed
    // place, this machine's ending against the remote's, not decided yet.
    const diff = byTestId('conflict-diff');
    await diff.waitForDisplayed({ timeout: 5_000 });
    await expect(diff).toHaveAttribute('data-places', '1');
    await expect(diff).toHaveAttribute('data-decided', '0');
    // A word diff: only the words that differ are marked.
    const text = async (id: string) => ((await diff.$(`[data-testid="${id}"]`).getProperty('textContent')) ?? '').toString();
    expect(await text('diff-removed')).toBe('desktop');
    expect(await text('diff-added')).toBe('laptop');
    expect(await text('conflict-place-text')).toContain('ending A');
    expect(((await byTestId('conflict-diff-text').getProperty('textContent')) ?? '').toString()).not.toContain('<<<<<<<');
    await expect(byTestId('conflict-diff-use')).toBeDisabled();
    await expect(byTestId('conflict-edit')).not.toExist();
    await expect(byTestId('conflict-ask-agent')).not.toExist();

    // On a phone every button of the dialog can be reached, also when the
    // dialog is taller than the screen.
    await asPhone();
    for (const id of ['conflict-ours', 'conflict-theirs', 'conflict-place-accept', 'conflict-place-reject', 'conflict-place-both', 'conflict-diff-use']) {
      await expectReachable(`[data-testid="${id}"]`);
    }
    await expectOnScreen('[data-testid="conflicts-abort"]');
    await expectOnScreen('[data-testid="conflicts-close"]');
    const undo = await enlarge('[data-testid="conflicts-dialog"]');
    for (const id of ['conflict-place-accept', 'conflict-diff-use', 'conflicts-abort', 'conflicts-close']) {
      await expectReachable(`[data-testid="${id}"]`);
    }
    await undo();
    await asDesktop();

    await byTestId('conflicts-abort').click();
    await byTestId('conflicts-abort-confirm').click();
    await conflicts().waitForExist({ reverse: true, timeout: 15_000 });
    expect(head()).toBe(before);
    expect(pageOnDisk()).toBe(local);
    expect(pageOnDisk()).not.toBe(laptop);
    expect(git('status', '--porcelain').trim()).toBe('');
    await dismissNotices();
  });

  it('resolves a text conflict by deciding its disputed place, then makes the merge commit and pushes', async () => {
    // The conflict of the aborted sync is still there: sync again.
    commitLeftovers();
    await syncFromCommandMode();
    await waitForConflictList();
    const diff = byTestId('conflict-diff');
    const place = byTestId('conflict-place');
    const use = byTestId('conflict-diff-use');
    await diff.waitForDisplayed({ timeout: 5_000 });

    // Accept, then undo: the place is open again and the text cannot be used.
    await byTestId('conflict-place-accept').click();
    await expect(place).toHaveAttribute('data-choice', 'remote');
    await expect(diff).toHaveAttribute('data-decided', '1');
    await expect(use).toBeEnabled();
    await byTestId('conflict-place-undo').click();
    await expect(place).toHaveAttribute('data-choice', '');
    await expect(use).toBeDisabled();

    await byTestId('conflict-place-both').click();
    await expect(place).toHaveAttribute('data-choice', 'both');
    await use.click();
    await expectMergedAndPushed();
    const page = pageOnDisk();
    expect(page).toContain('desktop ending A');
    expect(page).toContain('laptop ending A');
    expect(page.indexOf('desktop ending A')).toBeLessThan(page.indexOf('laptop ending A'));
    expect(page).not.toContain('<<<<<<<');
    expect(page).not.toContain('>>>>>>>');
    expect(git('log', '-1', '--format=%B')).toContain(`Cerbo-Resolved: ${INDEX_UUID} text edited by user\n`);
  });

  it('resolves a text conflict by taking the remote side', async () => {
    const { laptop } = await makeTextConflict('B');
    await byTestId('remote-sync').click();
    await waitForConflictList();
    await expect(byTestId('conflict-theirs')).toHaveText('Take theirs');
    await byTestId('conflict-theirs').click();
    await expectMergedAndPushed();
    expect(pageOnDisk()).toBe(laptop);
    expect(git('log', '-1', '--format=%B')).toContain(`Cerbo-Resolved: ${INDEX_UUID} text theirs by user\n`);
  });

  it('merges with the agent, whose resolution leaves the list, and then finishes the sync', async function () {
    this.timeout(120_000);
    // The agent may resolve without asking (`auto`), as a person allowed.
    await byTestId('right-tab-agent').click();
    const panel = byTestId('agent-panel');
    await panel.waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(async () => (await panel.getAttribute('data-view')) === 'ready', {
      timeout: 30_000,
      timeoutMsg: 'the Agent tab never became ready',
    });
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agent-permission-auto').click();
    const confirm = byTestId('agent-permission-confirm');
    if (await confirm.isExisting()) await confirm.$('.btn-danger').click();
    await browser.waitUntil(async () => (await byTestId('agent-permission').getAttribute('data-value')) === 'auto', {
      timeout: 10_000,
      timeoutMsg: 'the permission did not become auto',
    });
    writeAgentScript({
      turns: [
        [
          { do: 'mcp_call', tool: 'git_resolve', arguments: { object: INDEX_UUID, resolution: 'ours' } },
          { do: 'text', text: 'Kept the local ending.' },
        ],
      ],
    });

    const { local } = await makeTextConflict('C');
    await byTestId('remote-sync').click();
    await waitForConflictList();
    // One button for the whole sync, with a comment for the agent.
    await byTestId('conflicts-merge-agent').click();
    const comment = byTestId('conflicts-agent-comment-text');
    await comment.waitForDisplayed({ timeout: 5_000 });
    await asPhone();
    await expectOnScreen('[data-testid="conflicts-agent-comment-text"]');
    await expectOnScreen('[data-testid="conflicts-agent-send"]');
    await asDesktop();
    await comment.setValue('keep my ending 137');
    await byTestId('conflicts-agent-send').click();
    await byTestId('conflicts-asked').waitForExist({ timeout: 30_000 });
    // The comment went to the agent with the merge instruction.
    await browser.waitUntil(
      async () => ((await byTestId('agent-panel').getProperty('textContent')) ?? '').toString().includes('keep my ending 137'),
      { timeout: 15_000, timeoutMsg: 'the comment never reached the agent' },
    );
    // The list is read again: the agent's resolution leaves it.
    await browser.waitUntil(async () => (await conflicts().getAttribute('data-open')) === '0', {
      timeout: 60_000,
      interval: 500,
      timeoutMsg: 'the agent’s resolution never left the list',
    });
    await byTestId('conflicts-finish').click();
    await expectMergedAndPushed();
    expect(pageOnDisk()).toBe(local);
    expect(git('log', '-1', '--format=%B')).toMatch(new RegExp(`Cerbo-Resolved: ${INDEX_UUID} text ours by `));
  });
});
