import { $, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { FIXTURE_VAULT_ID, sessionVaultDir } from '../../session.ts';

// Spec `vault-layout-migration`, "Migration offered in the desktop app", and
// design D6: a vault that is its own repository keeps a plain Migrate next to
// "Commit and migrate". The session commits the old-layout vault in its own
// repository and detaches HEAD among two branches (this file's name holds
// `own-repo`, see session.ts), so Cerbo cannot commit there.

const dialog = () => $('[data-testid="migration-dialog"]');

function git(...args: string[]): string {
  return execFileSync('git', ['-C', sessionVaultDir(), ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

describe('migrating an old vault that is its own repository', () => {
  let head = '';

  it('offers Migrate and Commit and migrate', async () => {
    head = git('rev-parse', 'HEAD').trim();
    await dialog().waitForExist({ timeout: 30_000 });
    await expect($('[data-testid="migration-git-offer"]')).toBeExisting();
    await expect(dialog().$$('button')).toBeElementsArrayOfSize(3);
    await expect($('[data-testid="migration-migrate"]')).toBeEnabled();
    await expect($('[data-testid="migration-migrate-git"]')).toHaveText('Commit and migrate');
  });

  it('Commit and migrate on a detached HEAD fails and moves nothing', async () => {
    await $('[data-testid="migration-migrate-git"]').click();
    await $('[data-testid="migration-error"]').waitForExist({ timeout: 30_000 });
    await expect(dialog()).toBeExisting();
    const vault = sessionVaultDir();
    expect(existsSync(join(vault, '.cerbo', 'vault.toml'))).toBe(true);
    expect(existsSync(join(vault, 'cerbo.toml'))).toBe(false);
    expect(git('rev-parse', 'HEAD').trim()).toBe(head);
  });

  it('Migrate still migrates the vault, committing nothing', async () => {
    await expect($('[data-testid="migration-migrate"]')).toBeEnabled();
    await $('[data-testid="migration-migrate"]').click();
    await dialog().waitForExist({ reverse: true, timeout: 30_000 });
    const page = $('.page-list .page-btn');
    await page.waitForDisplayed({ timeout: 30_000 });

    const vault = sessionVaultDir();
    expect(existsSync(join(vault, '.cerbo'))).toBe(false);
    expect(readFileSync(join(vault, 'cerbo.toml'), 'utf8')).toContain(FIXTURE_VAULT_ID);
    expect(git('rev-parse', 'HEAD').trim()).toBe(head);
  });
});
