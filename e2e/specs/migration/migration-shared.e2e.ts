import { $, expect } from '@wdio/globals';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';

// Spec `vault-layout-migration`, "Migration inside another repository",
// scenario "Other files next to the vault": the session puts `notes.txt` next
// to the old-layout vault (this file's name holds `shared`, see session.ts).

describe('migrating a vault that shares its folder', () => {
  it('warns about the extra files and recommends moving the vault', async () => {
    const dialog = $('[data-testid="migration-dialog"]');
    await dialog.waitForExist({ timeout: 30_000 });
    const notices = $('[data-testid="migration-notices"]');
    await expect(notices).toBeExisting();
    const extra = await notices.$('li[data-kind="extra-files"]').getProperty('textContent');
    expect(extra).toContain('notes.txt');
    await expect(notices.$('li[data-kind="move-advice"]')).toBeExisting();
    // No repository is offered: Migrate and Cancel only.
    await expect(dialog.$$('button')).toBeElementsArrayOfSize(2);
  });

  it('enables Migrate only after the user confirms', async () => {
    const migrate = $('[data-testid="migration-migrate"]');
    await expect(migrate).toBeDisabled();
    await $('[data-testid="migration-confirm"]').click();
    await expect(migrate).toBeEnabled();
    await migrate.click();
    await $('[data-testid="migration-dialog"]').waitForExist({ reverse: true, timeout: 30_000 });
    const vault = sessionVaultDir();
    expect(existsSync(join(vault, 'cerbo.toml'))).toBe(true);
    expect(existsSync(join(vault, 'notes.txt'))).toBe(true);
  });
});
