import { $, $$, browser, expect } from '@wdio/globals';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { createPage } from '../vault/new-page-helpers.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { editorText, selectInEditor, setCaret, typeInEditor } from '../editor-helpers.ts';

// Page CRUD driven from the Write mode (task 3.2): a new page is made with
// Ctrl+N and named by typing over its title, edits autosave to page.md on disk,
// the formatting toolbar (Bold) and Mod-b / Mod-i edit the text, and the page
// is deleted from the page menu. Run on the desktop and the phone layout.
//
// The assertions read page.md itself, not the editor or the preview.

const openUuid = () => browser.execute(() => document.querySelector('.page-editor')?.getAttribute('data-page') ?? '');
const pageFile = (uuid: string) => join(sessionVaultDir(), 'vault', uuid, 'page.md');

async function diskHas(uuid: string, text: string, msg: string) {
  await browser.waitUntil(() => existsSync(pageFile(uuid)) && readFileSync(pageFile(uuid), 'utf8').includes(text), {
    timeout: 15_000,
    timeoutMsg: msg,
  });
}

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`page CRUD from the editor (${size})`, () => {
    const title = `Crud ${size} 137`;
    let uuid = '';

    before(async () => {
      await $$('.page-list .page-btn')[0].waitForDisplayed({ timeout: 30_000 });
      await asDesktop();
    });
    after(asDesktop);

    it('creates a page and writes its title to page.md', async () => {
      await createPage(title);
      await resize();
      uuid = await openUuid();
      expect(uuid).not.toBe('');
      await diskHas(uuid, `# ${title}`, 'the new page did not reach page.md');
    });

    it('autosaves typed text to page.md', async () => {
      await setCaret((await editorText()).length);
      await typeInEditor('\n\nbody-137');
      await diskHas(uuid, 'body-137', 'typed text did not reach page.md');
    });

    it('formats the selection with the Bold button', async () => {
      await expectOnScreen('[data-testid="page-editor-bold"]');
      await selectInEditor('body-137');
      await $('[data-testid="page-editor-bold"]').click();
      await browser.waitUntil(async () => (await editorText()).includes('**body-137**'), { timeout: 5_000 });
      await diskHas(uuid, '**body-137**', 'the bold text did not reach page.md');
    });

    it('formats with Ctrl+B and Ctrl+I', async () => {
      // Ctrl+B takes the bold marks off the selected word again, Ctrl+I makes it italic.
      await selectInEditor('body-137');
      await browser.keys(['Control', 'b']);
      await browser.waitUntil(async () => !(await editorText()).includes('**body-137**'), { timeout: 5_000 });
      await selectInEditor('body-137');
      await browser.keys(['Control', 'i']);
      await browser.waitUntil(async () => (await editorText()).includes('*body-137*'), { timeout: 5_000 });
    });

    it('deletes the page from the page menu', async () => {
      await $('[data-testid="toolbar-page-menu"]').click();
      const entry = $('.row-menu .menu-item[data-action="page.delete"]');
      await entry.waitForDisplayed({ timeout: 5_000 });
      await entry.click();
      const dialog = $('.confirm-modal');
      await dialog.waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('.confirm-modal .modal-actions');
      await dialog.$('button*=Delete').click();
      await dialog.waitForExist({ reverse: true, timeout: 10_000 });
      await browser.waitUntil(() => !existsSync(pageFile(uuid)), { timeout: 10_000, timeoutMsg: 'page.md is still on disk' });
    });
  });
}
