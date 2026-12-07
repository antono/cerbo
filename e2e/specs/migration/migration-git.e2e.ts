import { $, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { FIXTURE_VAULT_ID, sessionVaultDir } from '../../session.ts';

// Spec `vault-layout-migration`, "Safety commit before migration", scenario
// "No repository yet": the session registers an old-layout copy of the
// fixture vault in a folder of its own, inside no repository, and gives Cerbo
// a commit author in its own settings (see session.ts).

const dialog = () => $('[data-testid="migration-dialog"]');

/** Read the vault's repository back with the git program. */
function git(...args: string[]): string {
  return execFileSync('git', ['-C', sessionVaultDir(), '-c', 'core.quotePath=false', ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

describe('migrating an old vault with a new repository', () => {
  it('offers Create repository and migrate', async () => {
    await dialog().waitForExist({ timeout: 30_000 });
    await expect($('[data-testid="migration-git-offer"]')).toBeExisting();
    await expect(dialog().$$('button')).toBeElementsArrayOfSize(3);
    await expect($('[data-testid="migration-migrate-git"]')).toBeEnabled();
  });

  it('commits the old layout, migrates, commits the migration and opens the vault', async () => {
    await $('[data-testid="migration-migrate-git"]').click();
    await dialog().waitForExist({ reverse: true, timeout: 30_000 });
    const page = $('.page-list .page-btn');
    await page.waitForDisplayed({ timeout: 30_000 });

    const vault = sessionVaultDir();
    expect(existsSync(join(vault, '.cerbo'))).toBe(false);
    expect(readFileSync(join(vault, 'cerbo.toml'), 'utf8')).toContain(FIXTURE_VAULT_ID);
    expect(existsSync(join(vault, '.git'))).toBe(true);

    // Two commits: the old layout as it was, then the migration.
    const subjects = git('log', '--format=%s').trim().split('\n');
    expect(subjects).toEqual(['Migrate vault to flat layout', 'Save vault before layout migration']);
    for (const rev of ['HEAD', 'HEAD~1']) {
      expect(git('log', '-1', '--format=%B', rev)).toContain('Cerbo-Trigger: migrate');
    }
    expect(git('ls-tree', '-r', '--name-only', 'HEAD~1')).toContain('.cerbo/vault.toml');
    expect(git('ls-tree', '-r', '--name-only', 'HEAD')).not.toContain('.cerbo/');

    // The object moves are renames, not deletions and additions.
    const changes = git('diff', '-M', '--name-status', 'HEAD~1', 'HEAD').trim().split('\n');
    const renamedPages = changes.filter((l) => /^R\d*\t\.cerbo\/objects\/[^/]+\/page\.md\tvault\/[^/]+\/page\.md$/.test(l));
    expect(renamedPages.length).toBeGreaterThan(0);
    expect(changes.filter((l) => /^[AD]\t.*\/page\.md$/.test(l))).toEqual([]);
  });
});
