import { $, browser, expect } from '@wdio/globals';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// Spec `vault-layout-migration`, scenario "Vault from before 30 November
// 2026": the session's old-layout vault still has `.cerbo/ontology-map.json`
// (this file's name holds `too-old`, see session.ts). The dialog says why it
// cannot be migrated and offers Cancel only.

const dialog = () => $('[data-testid="migration-dialog"]');
const CANCEL = '[data-testid="migration-cancel"]';

async function expectRefusal() {
  await dialog().waitForExist({ timeout: 30_000 });
  const why = await $('[data-testid="migration-too-old"]').getProperty('textContent');
  expect(why).toContain('before 30 November 2026');
  expect(why).toContain('.cerbo/ontology-map.json');
  expect(why).toContain('cerbo import-vault');
  await expect($('[data-testid="migration-migrate"]')).not.toBeExisting();
  await expect($('[data-testid="migration-migrate-git"]')).not.toBeExisting();
  await expect(dialog().$$('button')).toBeElementsArrayOfSize(1);
}

function expectUntouched() {
  const vault = sessionVaultDir();
  expect(existsSync(join(vault, '.cerbo', 'ontology-map.json'))).toBe(true);
  expect(existsSync(join(vault, 'cerbo.toml'))).toBe(false);
  expect(existsSync(join(vault, '.git'))).toBe(false);
}

describe('opening a vault too old to migrate', () => {
  it('explains why and offers Cancel only', async () => {
    await expectRefusal();
    await expectOnScreen(CANCEL);
  });

  it('Enter does not migrate', async () => {
    await browser.keys('Enter');
    await expect(dialog()).toBeExisting();
    expectUntouched();
  });

  it('Cancel closes the dialog and changes nothing', async () => {
    await $(CANCEL).click();
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
    expectUntouched();
  });

  describe('on a phone', () => {
    before(async () => {
      await browser.refresh();
      await asPhone();
    });
    after(async () => {
      await asDesktop();
    });

    it('shows the reason and Cancel on screen', async () => {
      await expectRefusal();
      await expectOnScreen('[data-testid="migration-too-old"]');
      await expectOnScreen(CANCEL);
    });

    it('reaches Cancel when the dialog is taller than the screen', async () => {
      const undo = await enlarge('[data-testid="migration-dialog"]');
      try {
        await expectReachable(CANCEL);
        await $(CANCEL).click();
        await dialog().waitForExist({ reverse: true, timeout: 10_000 });
      } finally {
        await undo();
      }
      expectUntouched();
    });
  });
});
