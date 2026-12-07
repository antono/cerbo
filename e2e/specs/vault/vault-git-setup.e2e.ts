import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot, sessionVaultDir } from '../../session.ts';
import { git, indicator, setCerboIdentity } from './vault-git-helpers.ts';

// Change `add-git-setup-in-vault-info`, task 3.3: spec `vault-git`, "Git
// setup in Vault info". The session's vault is not in git (the session skips
// the repository for `vault-git-setup` specs). Enable git from Vault info,
// add a remote (a local bare repository; no network) and watch Sync push to
// it; an SSH URL is refused next to the field and changes nothing.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const text = async (id: string) => ((await byTestId(id).getProperty('textContent')) ?? '').toString().trim();
const bareDir = () => join(sessionRoot(), 'srv', 'notes.git');

async function openVaultInfo(): Promise<void> {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue('>vault info');
  const item = $('.search-modal [data-action="vault.info"]');
  await item.waitForExist({ timeout: 10_000, timeoutMsg: 'command mode does not offer vault.info' });
  await item.click();
  await byTestId('vault-info-dialog').waitForDisplayed({ timeout: 10_000 });
}

/** Type `url` into the open URL field and press Enter. */
async function enterUrl(url: string): Promise<void> {
  const field = byTestId('vault-info-remote-url');
  await field.waitForDisplayed({ timeout: 10_000 });
  await field.clearValue();
  if (url) await field.setValue(url);
  await browser.keys('Enter');
}

function remoteHead(): string {
  return execFileSync('git', ['--git-dir', bareDir(), 'rev-parse', 'refs/heads/main'], { encoding: 'utf8' }).trim();
}

describe('git setup in Vault info', () => {
  before(async () => {
    setCerboIdentity();
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    // Let the app finish what it writes after opening the vault, so the
    // first commit holds it and the sync below meets a clean vault.
    await browser.pause(3_000);
    mkdirSync(join(sessionRoot(), 'srv'), { recursive: true });
    execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch=main', bareDir()]);
  });

  it('enables git on a vault that is not in git', async () => {
    expect(existsSync(join(sessionVaultDir(), '.git'))).toBe(false);
    await expect(indicator()).not.toExist();
    await openVaultInfo();
    await byTestId('vault-info-enable-git').waitForDisplayed({ timeout: 15_000 });
    await byTestId('vault-info-enable-git').click();
    // No URL: git only, no remote and no sync.
    await enterUrl('');
    await byTestId('vault-info-commits').waitForExist({ timeout: 30_000 });
    expect(await text('vault-info-commits')).toBe('1');
    expect(git('rev-list', '--count', 'HEAD').trim()).toBe('1');
    expect(git('log', '-1', '--format=%B')).toContain('Cerbo-Trigger: init');
    expect(git('remote').trim()).toBe('');
    expect(await text('vault-info-no-remote')).toBe('none');
    // The git indicator shows without reopening the vault.
    await indicator().waitForExist({ timeout: 15_000 });
  });

  it('refuses an SSH URL next to the field and changes nothing', async () => {
    await byTestId('vault-info-add-remote').click();
    await enterUrl('git@forge.example:u/notes.git');
    await byTestId('vault-info-setup-error').waitForDisplayed({ timeout: 15_000 });
    expect(await text('vault-info-setup-error')).toContain('SSH remotes are not supported');
    expect(git('remote').trim()).toBe('');
    // Esc cancels the edit, not the dialog.
    await browser.keys('Escape');
    await byTestId('vault-info-git-setup').waitForExist({ reverse: true, timeout: 5_000 });
    await expect(byTestId('vault-info-dialog')).toBeDisplayed();
  });

  it('adds a remote, shows it and syncs to it at once', async () => {
    await byTestId('vault-info-add-remote').click();
    await enterUrl(bareDir());
    await byTestId('vault-info-origin').waitForExist({ timeout: 15_000 });
    expect(await text('vault-info-origin')).toBe(bareDir());
    expect(git('remote', 'get-url', 'origin').trim()).toBe(bareDir());
    // Sync ran: the bare repository has the vault's branch.
    await browser.waitUntil(
      async () => {
        try {
          return remoteHead() === git('rev-parse', 'HEAD').trim();
        } catch {
          return false;
        }
      },
      {
        timeout: 30_000,
        interval: 500,
        timeoutMsg: 'Sync never pushed to the new remote',
      },
    );
    await byTestId('sync-outcome').waitForExist({ timeout: 15_000 });
    expect(await byTestId('sync-outcome').getAttribute('data-kind')).toBe('done');
    await browser.keys('Escape');
    await byTestId('vault-info-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });
});
