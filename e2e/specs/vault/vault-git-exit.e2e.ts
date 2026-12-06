import { $, browser, expect } from '@wdio/globals';
import { editIndex, git, headMessage, startClean, setCerboIdentity, waitForChanges } from './vault-git-helpers.ts';

// Spec `application-lifecycle` "Secure Application Exit" (change
// `add-vault-git`, task 9.5): quitting commits the open git-backed vault's
// uncommitted changes with `Cerbo-Trigger: exit`, asking no agent and
// pushing nothing. When that commit fails (here: no git identity, since the
// session's daemon sees no user git config) the prompt shows the error and
// offers "Quit anyway" or "Cancel", and the changes stay uncommitted.

const modal = () => $('.confirm-modal');

async function quitFromCloseButton() {
  await $('[data-testid="toolbar-close"]').click();
  await modal().waitForDisplayed({ timeout: 5_000 });
  await expect(modal().$('h3')).toHaveText('Quit Application?');
  await modal().$('.btn-danger').click();
}

/** Wait in Node, with no WebDriver call: the app may be gone. */
async function waitFor(test: () => boolean, what: string, timeout = 20_000): Promise<void> {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (test()) return;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`timed out waiting for ${what}`);
}

describe('commit at exit', () => {
  before(async () => {
    await startClean();
  });

  it('shows the error and keeps running when the exit commit fails and the person cancels', async () => {
    const head = git('rev-parse', 'HEAD').trim();
    editIndex('unsaved thoughts 137');
    await waitForChanges(1);
    await quitFromCloseButton();
    await browser.waitUntil(async () => (await modal().$('h3').getText()) === 'Changes not committed', {
      timeout: 15_000,
      timeoutMsg: 'the failed exit commit was not shown',
    });
    expect(await modal().$('p').getText()).toContain('no commit identity');
    await expect(modal().$('.btn-danger')).toHaveText('Quit anyway');
    await expect(modal().$('.btn-ghost')).toHaveText('Cancel');
    await modal().$('.btn-ghost').click();
    await modal().waitForExist({ reverse: true, timeout: 5_000 });

    // Still running, nothing committed, the change still in the working tree.
    await expect($('[data-testid="window-toolbar"]')).toBeDisplayed();
    expect(git('rev-parse', 'HEAD').trim()).toBe(head);
    expect(git('status', '--porcelain')).toContain('page.md');
    await waitForChanges(1);
  });

  it('commits the changes with Cerbo-Trigger: exit, then quits', async () => {
    setCerboIdentity();
    const head = git('rev-parse', 'HEAD').trim();
    await quitFromCloseButton();
    // From here on the app ends: only the repository is looked at.
    await waitFor(() => git('rev-parse', 'HEAD').trim() !== head, 'the exit commit');
    const message = headMessage();
    expect(message).toMatch(/^Edit Index\n\nCerbo-Format: 1\n/);
    expect(message).toContain('Cerbo-Trigger: exit\n');
    expect(git('status', '--porcelain', '--', 'vault')).toBe('');
    expect(git('remote')).toBe('');
  });
});
