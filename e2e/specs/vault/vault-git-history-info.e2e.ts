import { $, browser, expect } from '@wdio/globals';
import { sessionVaultDir } from '../../session.ts';
import { editIndex, git, setCerboIdentity, startClean, waitForChanges } from './vault-git-helpers.ts';

// The History tab of the right panel (the commits that changed the open
// page, with each commit's diff), the Vault info dialog and the About dialog,
// in a git-backed vault.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const text = async (id: string) => ((await byTestId(id).getProperty('textContent')) ?? '').toString();

async function runCommand(query: string, id: string) {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue(`>${query}`);
  const item = $(`.search-modal [data-action="${id}"]`);
  await item.waitForExist({ timeout: 10_000, timeoutMsg: `command mode does not offer ${id}` });
  await item.click();
}

describe('History, Vault info and About', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
    await $('.page-list .page-btn').click();
  });

  it('lists the commits of the open page and shows a commit diff', async () => {
    editIndex('137 history line');
    await waitForChanges(1);
    git('add', '--all');
    git('commit', '--quiet', '--message=Add the history line');
    await waitForChanges(0);

    await browser.keys(['Control', 'Alt', '5']);
    await byTestId('history-panel').waitForDisplayed({ timeout: 10_000 });
    const entry = $('[data-testid="history-entry"]:first-child');
    await entry.waitForExist({ timeout: 15_000 });
    expect(await entry.getAttribute('data-commit')).toBe(git('rev-parse', 'HEAD').trim());
    expect(((await entry.getProperty('textContent')) ?? '').toString()).toContain('Add the history line');

    await entry.$('.entry-head').click();
    await byTestId('history-diff').waitForExist({ timeout: 15_000 });
    expect(await text('history-diff')).toContain('+137 history line');
  });

  it('shows the vault path, objects and commit count', async () => {
    await runCommand('vault info', 'vault.info');
    await byTestId('vault-info-dialog').waitForDisplayed({ timeout: 10_000 });
    await byTestId('vault-info-commits').waitForExist({ timeout: 15_000 });
    expect(await text('vault-info-path')).toBe(sessionVaultDir());
    expect(await text('vault-info-commits')).toBe(git('rev-list', '--count', 'HEAD').trim());
    expect(await text('vault-info-objects')).toContain('Pages');
    await browser.keys('Escape');
    await byTestId('vault-info-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('shows the version and the commit of the build', async () => {
    await runCommand('about', 'app.about');
    await byTestId('about-dialog').waitForDisplayed({ timeout: 10_000 });
    await byTestId('about-commit').waitForExist({ timeout: 10_000 });
    expect(await text('about-version-line')).toMatch(/^\d+\.\d+\.\d+/);
    expect(await text('about-commit')).toMatch(/^[0-9a-f]{7}(-dirty)?$/);
    await browser.keys('Escape');
    await byTestId('about-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });
});
