import { $, browser, expect } from '@wdio/globals';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { FIXTURE_VAULT_ID, sessionVaultDir } from '../../session.ts';

// Spec `vault-layout-migration`, "Migration offered in the desktop app": the
// session registers an old-layout copy of the fixture vault (`.cerbo/`, no
// `cerbo.toml`) in a folder of its own.

const dialog = () => $('[data-testid="migration-dialog"]');

describe('opening an old-layout vault', () => {
  it('shows the migration dialog before any page', async () => {
    await dialog().waitForExist({ timeout: 30_000 });
    await expect($('.page-list .page-btn')).not.toBeExisting();
    const rootFiles = await $('[data-testid="migration-root-files"]').getProperty('textContent');
    expect(rootFiles).toContain('cerbo.toml');
    // A vault in a folder of its own gets no warning, and Migrate is ready.
    await expect($('[data-testid="migration-notices"]')).not.toBeExisting();
    await expect($('[data-testid="migration-migrate"]')).toBeEnabled();
    // It has no repository yet: Create repository and migrate is offered too.
    await expect(dialog().$$('button')).toBeElementsArrayOfSize(3);
    await expect($('[data-testid="migration-migrate-git"]')).toBeEnabled();
  });

  it('Cancel changes nothing and leaves the vault closed', async () => {
    await $('[data-testid="migration-cancel"]').click();
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
    await expect($('.page-list .page-btn')).not.toBeExisting();
    const vault = sessionVaultDir();
    expect(existsSync(join(vault, '.cerbo', 'vault.toml'))).toBe(true);
    expect(existsSync(join(vault, 'cerbo.toml'))).toBe(false);
    expect(existsSync(join(vault, 'vault'))).toBe(false);
  });

  it('Migrate, declining the repository, moves the vault to the flat layout and opens it', async () => {
    // The next start asks again.
    await browser.refresh();
    await dialog().waitForExist({ timeout: 30_000 });
    await $('[data-testid="migration-migrate"]').click();
    await dialog().waitForExist({ reverse: true, timeout: 30_000 });

    const page = $('.page-list .page-btn');
    await page.waitForDisplayed({ timeout: 30_000 });
    await expect(page.$('.label')).toHaveElementProperty('textContent', 'Index');

    const vault = sessionVaultDir();
    expect(existsSync(join(vault, '.cerbo'))).toBe(false);
    expect(readFileSync(join(vault, 'cerbo.toml'), 'utf8')).toContain(FIXTURE_VAULT_ID);
    expect(existsSync(join(vault, 'vault'))).toBe(true);
    expect(existsSync(join(vault, 'README.md'))).toBe(true);
    expect(existsSync(join(vault, 'AGENTS.md'))).toBe(true);
    expect(readFileSync(join(vault, '.gitignore'), 'utf8')).not.toContain('.cerbo');
    // Scenario "Migrate without repository": no repository is created.
    expect(existsSync(join(vault, '.git'))).toBe(false);
  });
});
