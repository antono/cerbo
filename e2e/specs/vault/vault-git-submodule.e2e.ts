import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { SUBMODULE_VAULT_ID, submoduleCheckoutDir } from '../../session.ts';

// Change `add-vault-git`, task 9.6: spec `vault-git`, "Uninitialised
// submodule", scenario "Project cloned without recursion". The session
// registers, first, the empty `notes/` of a code project cloned without
// `--recursive`; its submodule URL is a local bare repository. No network.

const dialog = () => $('[data-testid="not-fetched-dialog"]');
const notes = () => join(submoduleCheckoutDir(), 'notes');

function projectGit(...args: string[]): string {
  return execFileSync('git', ['-C', submoduleCheckoutDir(), ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

describe('opening a vault that is an uninitialised submodule', () => {
  let projectHead = '';

  before(() => {
    projectHead = projectGit('rev-parse', 'HEAD').trim();
  });

  it('says the vault data is not fetched and offers to fetch it', async () => {
    await dialog().waitForExist({ timeout: 30_000 });
    await expect($('[data-testid="not-fetched-text"]')).toHaveText(expect.stringContaining('cloned without its submodules'));
    await expect($('[data-testid="not-fetched-fetch"]')).toBeEnabled();
    await expect($('.page-list .page-btn')).not.toBeExisting();
    expect(readdirSync(notes())).toEqual([]);
  });

  it('Cancel fetches nothing and leaves the vault closed', async () => {
    await $('[data-testid="not-fetched-cancel"]').click();
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
    await expect($('.page-list .page-btn')).not.toBeExisting();
    expect(readdirSync(notes())).toEqual([]);
  });

  it('Fetch checks out only that submodule and opens the vault', async () => {
    // The next start asks again.
    await browser.refresh();
    await dialog().waitForExist({ timeout: 30_000 });
    await $('[data-testid="not-fetched-fetch"]').click();
    await dialog().waitForExist({ reverse: true, timeout: 60_000 });

    const page = $('.page-list .page-btn');
    await page.waitForDisplayed({ timeout: 30_000 });
    await expect(page.$('.label')).toHaveElementProperty('textContent', 'Index');

    expect(readFileSync(join(notes(), 'cerbo.toml'), 'utf8')).toContain(SUBMODULE_VAULT_ID);
    expect(existsSync(join(notes(), '.git'))).toBe(true);
    // The project is unchanged: same HEAD, and the submodule is checked out
    // at the commit the project records (opening may refresh the vault's
    // guide blocks, which is the vault's own uncommitted change).
    expect(projectGit('rev-parse', 'HEAD').trim()).toBe(projectHead);
    expect(projectGit('status', '--porcelain', '--ignore-submodules=dirty').trim()).toBe('');
    // The vault is on its branch, not detached.
    const branch = execFileSync('git', ['-C', notes(), 'symbolic-ref', '--short', 'HEAD'], { encoding: 'utf8' }).trim();
    expect(branch).toBe('main');
  });
});
