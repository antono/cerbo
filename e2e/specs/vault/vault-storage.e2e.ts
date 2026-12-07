import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { FIXTURE_VAULT_ID, sessionRoot, sessionStorageDir, sessionVaultDir } from '../../session.ts';

// Spec `vault-storage` in the desktop app (change `add-vault-storage`, group
// 3): the move offer for a vault outside Cerbo's storage (Move, Not now,
// Never), "New vault" and "Add vault from git" into storage by default, and
// where the storage and a vault's folder are shown. The session's storage is
// `<root>/data/cerbo/vaults` (XDG_DATA_HOME); the fixture vault is at
// `<root>/vault`, outside it, and is not answered "Never" in this spec.

const repoRoot = resolve(import.meta.dirname, '..', '..', '..');
const CLONED_ID = '00000000-0000-4000-8000-000000000140';

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const offerBar = () => byTestId('move-offer');

function registry(): string {
  return readFileSync(join(sessionRoot(), 'config', 'cerbo', 'vaults.toml'), 'utf8');
}

function uiToml(): string {
  return readFileSync(join(sessionRoot(), 'config', 'cerbo', 'ui.toml'), 'utf8');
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
  await $('.page-list .page-btn').waitForDisplayed({ timeout: 60_000 });
}

/** The offer bar does not show within a while. */
async function expectNoOffer() {
  await browser.pause(2_000);
  expect(await offerBar().isExisting()).toBe(false);
}

async function runCommand(query: string, id: string) {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue(`>${query}`);
  const item = $(`.search-modal [data-action="${id}"]`);
  await item.waitForExist({ timeout: 10_000, timeoutMsg: `command mode does not offer ${id}` });
  await item.click();
}

async function openNewVaultFromSelector() {
  await byTestId('toolbar-vault').click();
  await byTestId('vault-selector-new').waitForDisplayed({ timeout: 10_000 });
  await byTestId('vault-selector-new').click();
  await byTestId('new-vault-dialog').waitForDisplayed({ timeout: 10_000 });
}

async function createVault(name: string, path: string) {
  await openNewVaultFromSelector();
  await byTestId('new-vault-name').setValue(name);
  if (path) await byTestId('new-vault-path').setValue(path);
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
  const fixture = join(repoRoot, 'test-vault');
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
  let fixtureFrom: string;
  let storage: string;

  before(async () => {
    await waitForPages();
    fixtureFrom = realpathSync(sessionVaultDir());
  });

  it('offers to move a vault outside storage, and "Not now" asks again next launch', async () => {
    await offerBar().waitForDisplayed({ timeout: 30_000 });
    await expect(offerBar()).toHaveAttribute('data-vault', FIXTURE_VAULT_ID);
    // The storage folder is made on first use.
    storage = realpathSync(sessionStorageDir());
    await expect(byTestId('move-offer-from')).toHaveElementProperty('textContent', fixtureFrom);
    await expect(byTestId('move-offer-to')).toHaveElementProperty('textContent', join(storage, FIXTURE_VAULT_ID));

    await byTestId('move-offer-not-now').click();
    await offerBar().waitForExist({ reverse: true, timeout: 5_000 });
    expect(uiToml()).not.toContain('moveOfferNever');

    // The next launch of the window asks again.
    await browser.refresh();
    await waitForPages();
    await offerBar().waitForDisplayed({ timeout: 30_000 });
  });

  it('moves the vault into storage and opens it there', async () => {
    // Scenario "Move into storage".
    await byTestId('move-offer-move').click();
    await offerBar().waitForExist({ reverse: true, timeout: 60_000 });
    const target = join(storage, FIXTURE_VAULT_ID);
    await browser.waitUntil(() => registry().includes(target), { timeout: 30_000, timeoutMsg: 'the registry does not name the new folder' });
    expect(readFileSync(join(target, 'cerbo.toml'), 'utf8')).toContain(FIXTURE_VAULT_ID);
    expect(existsSync(fixtureFrom)).toBe(false);
    expect(registry()).not.toContain(`path = "${fixtureFrom}"`);
    await waitForPages();
    expect(activeVaultId()).toBe(FIXTURE_VAULT_ID);
    // A vault in storage is not offered the move.
    await expectNoOffer();
  });

  it('creates a new vault in storage by default', async () => {
    // Spec "Create a vault in storage": the folder is optional and the dialog shows the storage.
    await openNewVaultFromSelector();
    await byTestId('new-vault-storage').waitForDisplayed({ timeout: 10_000 });
    expect(await byTestId('new-vault-storage').getText()).toContain(storage);
    await browser.keys('Escape');
    await byTestId('new-vault-dialog').waitForExist({ reverse: true, timeout: 5_000 });

    const id = await createVault('Braindump', '');
    const root = join(storage, id);
    expect(readFileSync(join(root, 'cerbo.toml'), 'utf8')).toContain(id);
    expect(registry()).toContain(root);
    // The README block is headed by the registry name, not by the id folder.
    expect(readFileSync(join(root, 'README.md'), 'utf8')).toContain('\n# Braindump\n');
    await expectNoOffer();
  });

  it('creates a vault in a chosen folder, which is offered the move until "Never"', async () => {
    // Scenario "Never".
    const folder = join(sessionRoot(), 'elsewhere', 'notes');
    const id = await createVault('Elsewhere', folder);
    expect(readFileSync(join(folder, 'cerbo.toml'), 'utf8')).toContain(id);
    await offerBar().waitForDisplayed({ timeout: 30_000 });
    await expect(offerBar()).toHaveAttribute('data-vault', id);

    await byTestId('move-offer-never').click();
    await offerBar().waitForExist({ reverse: true, timeout: 5_000 });
    await browser.waitUntil(() => uiToml().includes(id), { timeout: 10_000, timeoutMsg: 'Never was not remembered in ui.toml' });
    expect(uiToml()).toMatch(/^moveOfferNever = \[/m);

    await browser.refresh();
    await browser.waitUntil(() => activeVaultId() === id, { timeout: 30_000 });
    await byTestId('toolbar-vault').waitForDisplayed({ timeout: 30_000 });
    await expectNoOffer();
    expect(existsSync(join(folder, 'cerbo.toml'))).toBe(true);
  });

  it('clones into storage when no folder is given, named from the URL', async () => {
    // Spec "Clone into storage", scenario "Clone without a path".
    const bare = bareRepository();
    await runCommand('clone', 'vault.clone');
    await byTestId('clone-vault-dialog').waitForDisplayed({ timeout: 10_000 });
    await byTestId('clone-url').setValue(bare);
    await byTestId('clone-storage').waitForDisplayed({ timeout: 10_000 });
    expect(await byTestId('clone-storage').getText()).toContain(storage);
    await expect(byTestId('clone-name')).toHaveValue('braindump');
    await byTestId('clone-submit').click();

    await byTestId('clone-vault-dialog').waitForExist({ reverse: true, timeout: 60_000 });
    const root = join(storage, CLONED_ID);
    await browser.waitUntil(() => registry().includes(root), { timeout: 10_000, timeoutMsg: 'the clone is not registered in storage' });
    expect(existsSync(join(root, '.git'))).toBe(true);
    expect(registeredId('braindump')).toBe(CLONED_ID);
    await browser.waitUntil(() => activeVaultId() === CLONED_ID, { timeout: 30_000, timeoutMsg: 'the clone was not opened' });
    await expectNoOffer();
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
