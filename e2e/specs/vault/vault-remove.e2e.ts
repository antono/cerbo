import { $, $$, browser, expect } from '@wdio/globals';
import { appendFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { LONG_PATH_VAULT_ID, sessionRoot, sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// Spec `vault-management`, "Remove a vault from the desktop", and spec
// `command-palette`, "Command mode without a keyboard". The session registers
// the fixture vault and the long-path vault; this spec adds a third whose
// folder does not exist.

const GONE_ID = '00000000-0000-4000-8000-000000000140';
const rows = () => $$('[data-testid="vault-row"]');
const row = (id: string) => $(`[data-testid="vault-row"][data-vault-id="${id}"]`);
const selector = () => $('.vault-selector-modal');
const confirm = () => $('.confirm-modal');
const confirmButton = (label: string) => $('.confirm-modal .modal-actions').$(`button*=${label}`);
const searchInput = () => $('.search-modal .search-input');
const menuItem = (action: string) => $(`.row-menu .menu-item[data-action="${action}"]`);

async function openSelector() {
  await browser.keys(['Control', 'o']);
  await selector().waitForDisplayed({ timeout: 10_000 });
}

/**
 * The confirmation, asked from the selector. The selector fades out over the
 * confirmation: until it is gone it takes the clicks meant for the buttons.
 */
async function waitForConfirmFromSelector() {
  await confirm().waitForDisplayed({ timeout: 10_000 });
  await selector().waitForExist({ reverse: true, timeout: 10_000 });
}

/** Find a command in command mode as a phone does it (⋯, Show all commands, type) and tap it unless `run` is false. */
async function runCommandByTouch(text: string, action: string, run = true) {
  await $('[data-testid="toolbar-more"]').click();
  await menuItem('search.commands').waitForDisplayed({ timeout: 10_000 });
  await expectOnScreen('.row-menu .menu-item[data-action="search.commands"]');
  await menuItem('search.commands').click();
  await searchInput().waitForDisplayed({ timeout: 10_000 });
  await expect(searchInput()).toHaveValue('>');
  await browser.keys(text.split(''));
  const item = $(`.search-modal .command-item[data-action="${action}"]`);
  await item.waitForDisplayed({ timeout: 10_000 });
  if (run) await item.click();
}

describe('removing vaults from the list', () => {
  before(async () => {
    appendFileSync(
      join(sessionRoot(), 'config', 'cerbo', 'vaults.toml'),
      `\n[[vaults]]\nid = "${GONE_ID}"\nname = "Gone Vault"\npath = "${join(sessionRoot(), 'gone')}"\nisAuto = false\n`,
    );
    await browser.refresh();
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  });

  it('marks a vault whose folder is gone and offers to remove the missing ones', async () => {
    await openSelector();
    await expect(rows()).toBeElementsArrayOfSize(3);
    await row(GONE_ID).$('[data-testid="vault-missing"]').waitForDisplayed({ timeout: 10_000 });
    await expect($('[data-testid="vault-selector-remove-missing"]')).toHaveText(expect.stringContaining('(1)'));
  });

  it('removes one vault from the list after asking, and keeps its files', async () => {
    await row(LONG_PATH_VAULT_ID).$('[data-testid="vault-remove"]').click();
    await waitForConfirmFromSelector();
    expect(await confirm().getText()).toContain('Its files stay in');
    await confirmButton('Remove').click();
    // Back in the selector, one row fewer.
    await selector().waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(async () => (await rows().length) === 2, { timeout: 10_000, timeoutMsg: 'the vault is still listed' });
    expect(await row(LONG_PATH_VAULT_ID).isExisting()).toBe(false);
    // The open vault stays open.
    await expect($('.page-list .page-btn')).toBeDisplayed();
  });

  it('removes every vault whose folder is gone', async () => {
    await $('[data-testid="vault-selector-remove-missing"]').click();
    await waitForConfirmFromSelector();
    expect(await confirm().getText()).toContain('no longer exists');
    await confirmButton('Remove').click();
    await selector().waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(async () => (await rows().length) === 1, { timeout: 10_000, timeoutMsg: 'the missing vault is still listed' });
    expect(await $('[data-testid="vault-selector-remove-missing"]').isExisting()).toBe(false);
    await browser.keys('Escape');
    await selector().waitForExist({ reverse: true, timeout: 10_000 });
  });

  it('opens command mode from the ⋯ menu and switches back to pages without typing', async () => {
    await runCommandByTouch('theme', 'theme.toggle', false);
    await browser.keys('Escape');
    await $('.search-modal').waitForExist({ reverse: true, timeout: 10_000 });

    await $('[data-testid="toolbar-search"]').click();
    await searchInput().waitForDisplayed({ timeout: 10_000 });
    await browser.keys('137'.split(''));
    await $('[data-testid="search-mode-commands"]').click();
    await expect(searchInput()).toHaveValue('>137');
    await $('[data-testid="search-mode-pages"]').click();
    await expect(searchInput()).toHaveValue('137');
    await browser.keys('Escape');
    await $('.search-modal').waitForExist({ reverse: true, timeout: 10_000 });
  });

  describe('on a phone', () => {
    before(asPhone);
    after(asDesktop);

    it('reaches command mode and its switch from the toolbar', async () => {
      await runCommandByTouch('switch vault', 'vault.switch');
      await selector().waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('[data-testid="vault-row"] [data-testid="vault-remove"]');
      await browser.keys('Escape');
      await selector().waitForExist({ reverse: true, timeout: 10_000 });

      await $('[data-testid="toolbar-search"]').click();
      await searchInput().waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('[data-testid="search-mode-pages"]');
      await expectOnScreen('[data-testid="search-mode-commands"]');
      await browser.keys('Escape');
      await $('.search-modal').waitForExist({ reverse: true, timeout: 10_000 });
    });

    it('asks before removing the open vault, with its buttons reachable', async () => {
      await runCommandByTouch('remove vault', 'vault.remove');
      await confirm().waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('.confirm-modal .btn-danger');
      const undo = await enlarge('.confirm-modal');
      await expectReachable('.confirm-modal .btn-danger');
      await undo();

      await confirmButton('Remove').click();
      await confirm().waitForExist({ reverse: true, timeout: 10_000 });
      // The last vault went: the window has none, and its files stay.
      await $('.page-list .page-btn').waitForExist({ reverse: true, timeout: 10_000 });
      expect(existsSync(join(sessionVaultDir(), 'cerbo.toml'))).toBe(true);
    });
  });
});
