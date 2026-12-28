import { $, $$, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import {
  FIXTURE_VAULT_ID,
  sessionRoot,
  sessionStorageDir,
  UNSUFFIXED_VAULT_ID,
  UNSUFFIXED_VAULT_NAME,
  unsuffixedVaultDir,
} from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// Specs `vault-storage` and `vault-folder-name` in the desktop app (change
// `cerbo-vault-folder-suffix`): a vault folder without `.cerbo` is renamed
// before it opens (Rename folder / Cancel), "New vault" and "Add vault from
// git" go into storage as `<slug>.cerbo` and show that folder, a clone of a
// repository not named `<slug>.cerbo.git` is warned about, Rename in Vault
// info renames the folder too, and the storage and a vault's folder are
// shown. The session's storage is `<root>/data/cerbo/vaults`
// (XDG_DATA_HOME); `<root>/elsewhere/Old Notes` is a registered vault whose
// folder lacks `.cerbo`.

const repoRoot = resolve(import.meta.dirname, '..', '..', '..');
const CLONED_ID = '00000000-0000-4000-8000-000000000140';

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const renameDialog = () => byTestId('folder-rename-dialog');

function registry(): string {
  return readFileSync(join(sessionRoot(), 'config', 'cerbo', 'vaults.toml'), 'utf8');
}

function activeVaultId(): string | undefined {
  const state = join(sessionRoot(), 'cache', 'cerbo', 'state.toml');
  if (!existsSync(state)) return undefined;
  return /^activeVaultId = "(.*)"$/m.exec(readFileSync(state, 'utf8'))?.[1];
}

/** The id of the registered vault named `name`. */
function registeredId(name: string): string {
  const entry = registry()
    .split('[[vaults]]')
    .find((block) => block.includes(`name = "${name}"`));
  const id = entry && /^id = "(.*)"$/m.exec(entry)?.[1];
  if (!id) throw new Error(`no vault named ${name} in ${registry()}`);
  return id;
}

async function waitForPages() {
  await browser.waitUntil(async () => (await $$('.page-list .page-btn')).length > 0, {
    timeout: 60_000,
    timeoutMsg: 'the vault did not list any pages',
  });
}

/** Pick the vault `id` in the vault switcher (command mode works at any size). */
async function switchTo(id: string) {
  await runCommand('switch vault', 'vault.switch');
  const row = $(`[data-testid="vault-row"][data-vault-id="${id}"] .vault-item`);
  await row.waitForDisplayed({ timeout: 10_000 });
  await row.click();
  // The selector fades out while the next dialog opens: until it is gone it
  // covers that dialog's buttons.
  await $('.vault-selector-modal').waitForExist({ reverse: true, timeout: 5_000 });
}

async function openVaultInfo() {
  await runCommand('vault info', 'vault.info');
  await byTestId('vault-info-dialog').waitForDisplayed({ timeout: 10_000 });
}

async function runCommand(query: string, id: string) {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue(`>${query}`);
  const item = $(`.search-modal [data-action="${id}"]`);
  await item.waitForExist({ timeout: 10_000, timeoutMsg: `command mode does not offer ${id}` });
  await item.click();
  await $('.search-modal').waitForExist({ reverse: true, timeout: 5_000 });
}

async function openNewVaultFromSelector() {
  await byTestId('toolbar-vault').click();
  await byTestId('vault-selector-new').waitForDisplayed({ timeout: 10_000 });
  await byTestId('vault-selector-new').click();
  await $('.vault-selector-modal').waitForExist({ reverse: true, timeout: 5_000 });
  await byTestId('new-vault-dialog').waitForDisplayed({ timeout: 10_000 });
}

async function createVault(name: string, path: string) {
  await openNewVaultFromSelector();
  await byTestId('new-vault-name').setValue(name);
  if (path) await byTestId('new-vault-path').setValue(path);
  await browser.waitUntil(async () => byTestId('new-vault-submit').isEnabled(), { timeout: 5_000, timeoutMsg: 'Create stays disabled' });
  await byTestId('new-vault-submit').click();
  await byTestId('new-vault-dialog').waitForExist({ reverse: true, timeout: 60_000 });
  await browser.waitUntil(() => registry().includes(`name = "${name}"`), { timeout: 10_000, timeoutMsg: `${name} was not registered` });
  const id = registeredId(name);
  await browser.waitUntil(() => activeVaultId() === id, { timeout: 30_000, timeoutMsg: `${name} was not opened` });
  return id;
}

function git(dir: string, ...args: string[]): string {
  return execFileSync('git', ['-C', dir, '-c', 'user.name=E2E', '-c', 'user.email=e2e@example.com', ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

/** A bare repository `<root>/srv/braindump.git` holding a copy of the fixture vault with its own id. */
function bareRepository(): string {
  const root = sessionRoot();
  const bare = join(root, 'srv', 'braindump.git');
  mkdirSync(join(root, 'srv'), { recursive: true });
  execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch=main', bare]);
  const work = join(root, 'work-braindump');
  mkdirSync(work, { recursive: true });
  const fixture = join(repoRoot, 'test-vault.cerbo');
  for (const entry of ['vault', 'README.md', 'AGENTS.md', '.gitignore']) {
    if (existsSync(join(fixture, entry))) cpSync(join(fixture, entry), join(work, entry), { recursive: true });
  }
  const config = readFileSync(join(fixture, 'cerbo.toml'), 'utf8').replace(/^id = ".*"$/m, `id = "${CLONED_ID}"`);
  writeFileSync(join(work, 'cerbo.toml'), config);
  git(work, 'init', '--quiet', '--initial-branch=main');
  git(work, 'add', '--all');
  git(work, 'commit', '--quiet', '--message=vault');
  git(work, 'push', '--quiet', bare, 'main');
  return bare;
}

describe('vault storage', () => {
  let storage: string;
  const oldFolder = () => realpathSync(unsuffixedVaultDir());
  const renamedFolder = () => join(sessionRoot(), 'elsewhere', 'old-notes.cerbo');

  before(waitForPages);

  it('asks to rename a vault folder without .cerbo before it opens, and Cancel leaves it closed', async () => {
    // Spec `vault-folder-name`, "Required rename in the desktop app".
    const from = oldFolder();
    await switchTo(UNSUFFIXED_VAULT_ID);
    await renameDialog().waitForDisplayed({ timeout: 30_000 });
    await expect(renameDialog()).toHaveAttribute('data-vault', UNSUFFIXED_VAULT_ID);
    await expect(byTestId('folder-rename-from')).toHaveElementProperty('textContent', from);
    await expect(byTestId('folder-rename-to')).toHaveElementProperty('textContent', join(realpathSync(join(sessionRoot(), 'elsewhere')), 'old-notes.cerbo'));
    expect(await byTestId('folder-rename-text').getText()).toContain(UNSUFFIXED_VAULT_NAME);

    await byTestId('folder-rename-cancel').click();
    await renameDialog().waitForExist({ reverse: true, timeout: 5_000 });
    expect(existsSync(join(from, 'cerbo.toml'))).toBe(true);
    expect(activeVaultId()).toBe(FIXTURE_VAULT_ID);
  });

  it('on a phone, reaches Rename folder and Cancel, also when the dialog is taller than the screen', async () => {
    await asPhone();
    try {
      await switchTo(UNSUFFIXED_VAULT_ID);
      await renameDialog().waitForDisplayed({ timeout: 30_000 });
      await expectOnScreen('[data-testid="folder-rename-rename"]');
      await expectOnScreen('[data-testid="folder-rename-cancel"]');
      const undo = await enlarge('[data-testid="folder-rename-dialog"]');
      try {
        await expectReachable('[data-testid="folder-rename-rename"]');
        await expectReachable('[data-testid="folder-rename-cancel"]');
      } finally {
        await undo();
      }
      await byTestId('folder-rename-cancel').click();
      await renameDialog().waitForExist({ reverse: true, timeout: 5_000 });
    } finally {
      await asDesktop();
    }
  });

  it('renames the folder to <slug>.cerbo and opens the vault', async () => {
    const from = oldFolder();
    await switchTo(UNSUFFIXED_VAULT_ID);
    await renameDialog().waitForDisplayed({ timeout: 30_000 });
    await byTestId('folder-rename-rename').click();
    await renameDialog().waitForExist({ reverse: true, timeout: 60_000 });
    await browser.waitUntil(() => activeVaultId() === UNSUFFIXED_VAULT_ID, { timeout: 30_000, timeoutMsg: 'the renamed vault was not opened' });
    await waitForPages();
    expect(existsSync(from)).toBe(false);
    expect(readFileSync(join(renamedFolder(), 'cerbo.toml'), 'utf8')).toContain(UNSUFFIXED_VAULT_ID);
    expect(registry()).toContain(realpathSync(renamedFolder()));
    expect(registry()).toContain(`name = "${UNSUFFIXED_VAULT_NAME}"`);
  });

  it('creates a new vault in storage as <slug>.cerbo, and shows that folder', async () => {
    // Spec `vault-storage`, "Create a vault in storage"; `vault-folder-name`, "Slug from the vault name".
    await openNewVaultFromSelector();
    await byTestId('new-vault-name').setValue('My Braindump');
    await byTestId('new-vault-storage').waitForDisplayed({ timeout: 10_000 });
    await expect(byTestId('new-vault-folder')).toHaveElementProperty('textContent', 'my-braindump.cerbo');
    await browser.keys('Escape');
    await byTestId('new-vault-dialog').waitForExist({ reverse: true, timeout: 5_000 });

    const id = await createVault('My Braindump', '');
    storage = realpathSync(sessionStorageDir());
    const root = join(storage, 'my-braindump.cerbo');
    expect(readFileSync(join(root, 'cerbo.toml'), 'utf8')).toContain(id);
    expect(registry()).toContain(root);
    // The README block is headed by the vault's name, not by its folder.
    expect(readFileSync(join(root, 'README.md'), 'utf8')).toContain('\n# My Braindump\n');
  });

  it('wants a chosen folder to end in .cerbo', async () => {
    await openNewVaultFromSelector();
    await byTestId('new-vault-name').setValue('Elsewhere');
    await byTestId('new-vault-path').setValue(join(sessionRoot(), 'elsewhere', 'notes'));
    await byTestId('new-vault-problem').waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('new-vault-problem').getText()).toContain('.cerbo');
    expect(await byTestId('new-vault-submit').isEnabled()).toBe(false);
    await browser.keys('Escape');
    await byTestId('new-vault-dialog').waitForExist({ reverse: true, timeout: 5_000 });

    const folder = join(sessionRoot(), 'elsewhere', 'notes.cerbo');
    const id = await createVault('Elsewhere', folder);
    expect(readFileSync(join(folder, 'cerbo.toml'), 'utf8')).toContain(id);
  });

  it('clones into storage as <slug>.cerbo and warns about a repository without .cerbo.git', async () => {
    // Spec `vault-storage`, "Clone into storage"; `vault-folder-name`, "Folder name of a clone" and
    // "Warning for a repository without the suffix".
    const bare = bareRepository();
    await runCommand('clone', 'vault.clone');
    await byTestId('clone-vault-dialog').waitForDisplayed({ timeout: 10_000 });
    await byTestId('clone-url').setValue(bare);
    await byTestId('clone-storage').waitForDisplayed({ timeout: 10_000 });
    expect(await byTestId('clone-storage').getText()).toContain(storage);
    await expect(byTestId('clone-folder')).toHaveElementProperty('textContent', 'braindump.cerbo');
    await byTestId('clone-url-warning').waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('clone-url-warning').getText()).toContain('braindump.cerbo.git');
    await expect(byTestId('clone-name')).toHaveValue('braindump');
    await byTestId('clone-submit').click();

    await byTestId('clone-vault-dialog').waitForExist({ reverse: true, timeout: 60_000 });
    const root = join(storage, 'braindump.cerbo');
    await browser.waitUntil(() => registry().includes(root), { timeout: 10_000, timeoutMsg: 'the clone is not registered in storage' });
    expect(existsSync(join(root, '.git'))).toBe(true);
    expect(registeredId('braindump')).toBe(CLONED_ID);
    await browser.waitUntil(() => activeVaultId() === CLONED_ID, { timeout: 30_000, timeoutMsg: 'the clone was not opened' });
  });

  it('renames the open vault and its folder from Vault info', async () => {
    // Spec `vault-folder-name`, "Rename a vault with its folder".
    await waitForPages();
    await openVaultInfo();
    await byTestId('vault-info-rename').click();
    const input = byTestId('vault-info-rename-input');
    await input.waitForDisplayed({ timeout: 5_000 });
    await input.clearValue();
    await input.setValue('Second Brain');
    await expect(byTestId('vault-info-rename-folder')).toHaveText(expect.stringContaining('second-brain.cerbo'));
    await byTestId('vault-info-rename-save').click();
    const root = join(storage, 'second-brain.cerbo');
    await browser.waitUntil(() => registry().includes(root), { timeout: 60_000, timeoutMsg: 'the registry does not name the renamed folder' });
    await byTestId('vault-info-name').waitForDisplayed({ timeout: 30_000 });
    await expect(byTestId('vault-info-name')).toHaveElementProperty('textContent', 'Second Brain');
    expect(existsSync(join(storage, 'braindump.cerbo'))).toBe(false);
    expect(registeredId('Second Brain')).toBe(CLONED_ID);
    expect(readFileSync(join(root, 'README.md'), 'utf8')).toContain('\n# Second Brain\n');
    await expect(byTestId('vault-info-path')).toHaveText(expect.stringContaining('second-brain.cerbo'));
    await browser.waitUntil(() => activeVaultId() === CLONED_ID, { timeout: 30_000, timeoutMsg: 'the renamed vault is not open' });
    await browser.keys('Escape');
    await byTestId('vault-info-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('on a phone, reaches the vault name field and its buttons in Vault info', async () => {
    await asPhone();
    try {
      await openVaultInfo();
      await expectOnScreen('[data-testid="vault-info-rename"]');
      await byTestId('vault-info-rename').click();
      await byTestId('vault-info-rename-input').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="vault-info-rename-input"]');
      await expectOnScreen('[data-testid="vault-info-rename-save"]');
      await browser.keys('Escape');
      await byTestId('vault-info-rename').waitForDisplayed({ timeout: 5_000 });
      await browser.keys('Escape');
      await byTestId('vault-info-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    } finally {
      await asDesktop();
    }
  });

  it('shows the folder of the open vault in the vault menu and the storage in About', async () => {
    // Spec "Show a vault's folder" (the visible parts; the file manager itself is not driven).
    await byTestId('toolbar-vault').click();
    await byTestId('vault-selector-show-folder').waitForDisplayed({ timeout: 10_000 });
    await browser.keys('Escape');
    await $('.vault-selector-modal').waitForExist({ reverse: true, timeout: 10_000 });

    // Command mode offers it too.
    await browser.keys(['Control', 'Shift', 'p']);
    await $('.search-modal .search-input').setValue('>file manager');
    await $('.search-modal [data-action="vault.showFolder"]').waitForExist({ timeout: 10_000 });
    await browser.keys('Escape');
    await $('.search-modal').waitForExist({ reverse: true, timeout: 5_000 });

    await runCommand('about', 'app.about');
    await byTestId('about-dialog').waitForDisplayed({ timeout: 10_000 });
    await byTestId('about-vault-storage').waitForExist({ timeout: 10_000 });
    await expect(byTestId('about-vault-storage')).toHaveElementProperty('textContent', storage);
    await browser.keys('Escape');
    await byTestId('about-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });
});
