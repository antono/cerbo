import { $, browser, expect } from '@wdio/globals';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';

// Spec `vault-tree-view`, "No tree.toml", scenario "Flat vault from an
// earlier build": the session copies the fixture vault with a `<root>/tree.toml`
// that pins `archive/2025` (this file's name holds `leftover-tree`, see
// session.ts). Opening the vault moves it into the default view object.

/** The `view.toml` files under `vault/` that hold `all_pages = true`. */
function defaultViewFiles(vault: string): string[] {
  const objects = join(vault, 'vault');
  return readdirSync(objects)
    .map((uuid) => join(objects, uuid, 'view.toml'))
    .filter((file) => existsSync(file) && readFileSync(file, 'utf8').includes('all_pages = true'));
}

describe('a flat vault with a leftover tree.toml', () => {
  it('shows the pinned folder from the file', async () => {
    const archive = $('.page-list .item.folder[data-path="archive"]');
    await archive.waitForExist({ timeout: 30_000 });
    await expect($('.page-list .item.folder[data-path="archive/2025"]')).toBeExisting();
  });

  it('moved the layout into the default view object and removed the file', async () => {
    const vault = sessionVaultDir();
    await browser.waitUntil(async () => !existsSync(join(vault, 'tree.toml')), { timeout: 10_000 });
    const views = defaultViewFiles(vault);
    expect(views).toHaveLength(1);
    expect(readFileSync(views[0], 'utf8')).toContain('pinned = ["archive/2025"]');
  });
});
