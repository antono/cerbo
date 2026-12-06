import { $, browser, expect } from '@wdio/globals';

// Spec `vault-git-credentials`, "Forget credentials" (change `add-vault-git`,
// task 6.3): the desktop settings entry. Opened from the ⋯ menu, it lists the
// remote hosts of git-backed vaults; this session's vault has no git remote,
// so it says so. Nothing is forgotten here: the test never writes to the
// machine's credential store.

const tb = (id: string) => $(`[data-testid="${id}"]`);
const menuItem = (action: string) => $(`.row-menu .menu-item[data-action="${action}"]`);

describe('git credentials settings', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  });

  it('opens from the ⋯ menu, explains the store and closes with Escape', async () => {
    await tb('toolbar-more').click();
    const entry = menuItem('git.credentials');
    await entry.waitForDisplayed({ timeout: 5_000 });
    await expect(entry.$('.menu-label')).toHaveElementProperty('textContent', 'Git credentials');
    await entry.click();

    const dialog = $('.git-credentials');
    await dialog.waitForDisplayed({ timeout: 5_000 });
    // The overview loaded: either the empty state or the note that nothing
    // can be remembered (a machine without a credential store).
    await browser.waitUntil(
      async () => {
        const text = String(await dialog.getProperty('textContent'));
        return text.includes('No vault has a remote yet.') || text.includes('not remembered');
      },
      { timeout: 10_000, timeoutMsg: 'the credentials overview did not load' },
    );
    expect(await $('#git-credentials-host').isExisting()).toBe(true);

    await browser.keys('Escape');
    await dialog.waitForExist({ reverse: true, timeout: 5_000 });
  });
});
