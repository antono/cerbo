import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot, writeAgentScript } from '../../session.ts';
import { INDEX_UUID, editIndex, git, headMessage, indicator, setCerboIdentity, startClean, waitForChanges } from './vault-git-helpers.ts';

// Change `add-vault-git`, tasks 9.1 and 9.2: the git status indicator of a
// git-backed vault (changes, ahead/behind, last fetch) and the Commit dialog
// (spec `vault-git` "Agent drafts the commit message"): subject and trailers
// at once, the body drafted by the vault's agent (the scripted fake agent),
// editable, and a commit without a body when the draft does not come within
// 30 seconds. The vault has a local bare repository as `origin`; nothing
// here touches the network.

const dialog = () => $('[data-testid="commit-dialog"]');
const byTestId = (id: string) => $(`[data-testid="${id}"]`);

function bodyText(): Promise<string> {
  return browser.execute(() => (document.querySelector('[data-testid="commit-body"]') as HTMLTextAreaElement | null)?.value ?? '');
}

async function openDialog() {
  await indicator().click();
  await dialog().waitForDisplayed({ timeout: 10_000 });
}

describe('git status indicator and Commit dialog', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
    // A local `origin` holding the branch, so ahead/behind can be counted.
    const bare = join(sessionRoot(), 'srv', 'notes.git');
    mkdirSync(join(sessionRoot(), 'srv'), { recursive: true });
    execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch=main', bare]);
    git('remote', 'add', 'origin', bare);
    git('push', '--quiet', '-u', 'origin', 'main');
  });

  it('shows the changes to commit and how the branch stands', async () => {
    await waitForChanges(0);
    await expect(indicator()).toHaveAttribute('data-ahead', '0');
    await expect(indicator()).toHaveAttribute('data-behind', '0');
    // The tooltip says when the last fetch was; the toolbar shows no time. The
    // daemon of a git session fetches every second, maybe already since the push.
    await expect(byTestId('git-status-fetched')).not.toExist();
    expect(await indicator().getAttribute('title')).toContain('up to date with the remote');
    expect(await indicator().getAttribute('title')).toMatch(/last fetch (never|just now)$/);

    editIndex('day two 137');
    await waitForChanges(1);
    await expect(byTestId('git-status-count')).toHaveText('1');
  });

  it('shows the subject at once, not the trailers, then fills in the agent’s draft', async () => {
    // The agent takes a moment, so the dialog is seen before the draft.
    writeAgentScript({ turns: [[{ do: 'sleep', ms: 2_000 }, { do: 'text', text: 'Planned the second day of the trip.' }]] });
    await openDialog();
    await expect(byTestId('commit-subject')).toHaveText('Edit Index');
    // Trailers are data for tools: committed, never shown (change
    // `hide-commit-trailers`).
    await expect(byTestId('commit-trailers')).not.toExist();
    expect(await dialog().getText()).not.toMatch(/Cerbo-|Co-authored-by/);
    await expect(dialog()).toHaveAttribute('data-draft', 'drafting');

    await browser.waitUntil(async () => (await bodyText()) === 'Planned the second day of the trip.', {
      timeout: 25_000,
      timeoutMsg: 'the agent’s draft never filled the body',
    });
    await expect(dialog()).toHaveAttribute('data-draft', 'drafted');

    // The body stays editable.
    await byTestId('commit-body').setValue('Planned the second day of the trip. Booked 137 rooms.');
    await byTestId('commit-confirm').click();
    await dialog().waitForExist({ reverse: true, timeout: 15_000 });

    const message = headMessage();
    expect(message).toMatch(/^Edit Index\n\nPlanned the second day of the trip\. Booked 137 rooms\.\n\n/);
    expect(message).toContain('Cerbo-Trigger: user\n');
    expect(message).toContain(`Cerbo-Object: page ${INDEX_UUID} edited "Index"\n`);

    await waitForChanges(0);
    // Committed, not pushed: one commit ahead of origin.
    await browser.waitUntil(async () => (await indicator().getAttribute('data-ahead')) === '1', {
      timeout: 10_000,
      timeoutMsg: 'the indicator never showed the commit ahead of origin',
    });
    expect(git('rev-parse', 'origin/main').trim()).not.toBe(git('rev-parse', 'HEAD').trim());
  });

  it('offers to commit without a body when the draft takes more than 30 seconds', async function () {
    this.timeout(90_000);
    writeAgentScript({ turns: [[{ do: 'sleep', ms: 45_000 }, { do: 'text', text: 'too late' }]] });
    editIndex('day three');
    await waitForChanges(1);
    await openDialog();
    await expect(byTestId('commit-subject')).toHaveText('Edit Index');
    await expect(dialog()).toHaveAttribute('data-draft', 'drafting');
    await browser.waitUntil(async () => (await dialog().getAttribute('data-draft')) === 'timedOut', {
      timeout: 40_000,
      interval: 1_000,
      timeoutMsg: 'the dialog kept waiting for the draft',
    });
    expect(await bodyText()).toBe('');
    expect(await byTestId('commit-draft-note').getText()).toContain('30 seconds');
    // The vault has a remote: Commit & sync is the main action, Commit only
    // commits without syncing (change `slim-window-toolbar`).
    await expect(dialog()).toHaveAttribute('data-mode', 'commit-sync');
    await expect(byTestId('commit-sync')).toExist();
    expect(((await byTestId('commit-confirm').getProperty('textContent')) ?? '').toString().trim()).toBe('Commit only');
    await byTestId('commit-confirm').click();
    await dialog().waitForExist({ reverse: true, timeout: 15_000 });

    const message = headMessage();
    expect(message).toMatch(/^Edit Index\n\nCerbo-Format: 1\n/);
    expect(message).not.toContain('too late');
    await waitForChanges(0);
  });

  it('says there is nothing to commit in a clean vault', async () => {
    await openDialog();
    await byTestId('commit-nothing').waitForDisplayed({ timeout: 10_000 });
    await expect(byTestId('commit-confirm')).not.toBeExisting();
    // Nothing to commit, but a remote: the dialog offers Sync.
    await expect(dialog()).toHaveAttribute('data-mode', 'sync');
    await browser.keys('Escape');
    await dialog().waitForExist({ reverse: true, timeout: 5_000 });
  });
});
