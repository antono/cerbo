import { $, browser, expect } from '@wdio/globals';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { LARGE_PAGE_UUID, largePageMarkdown } from '../../fixtures/large-page.ts';
import { sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone } from '../phone.ts';
import { blurActive, caret, editorInput, editorText, focusEditor, setCaret, typeInEditor } from '../editor-helpers.ts';

// Markdown is the edited text (task 4.8): the Write mode shows a styled view
// of the page, but the text is the markdown file's. Opening the 137 KB
// fixture page, walking the caret through it and leaving does not save it
// (bytes and mtime unchanged); changing one word changes only that word.

const SAVE_WAIT_MS = 2_500;
const pageFile = () => join(sessionVaultDir(), 'vault', LARGE_PAGE_UUID, 'page.md');

async function openLargePageInWrite() {
  const row = $(`.page-list .item.page[data-uuid="${LARGE_PAGE_UUID}"] .page-btn`);
  await row.waitForDisplayed({ timeout: 30_000 });
  await browser.waitUntil(
    async () => {
      const active = await browser.execute(
        (id: string) => !!document.querySelector(`.page-list .item.page.active[data-uuid="${id}"]`),
        LARGE_PAGE_UUID,
      );
      if (!active) await row.click().catch(() => {});
      return active;
    },
    { timeout: 30_000, interval: 1_000, timeoutMsg: 'the large page did not open' },
  );
  if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
  await editorInput().waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(async () => (await editorText()).length > 100_000, { timeout: 20_000, timeoutMsg: 'the page text did not load' });
}

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`markdown is the edited text (${size})`, () => {
    let original = '';
    let mtime = 0;

    before(async () => {
      await asDesktop();
      await openLargePageInWrite();
      await resize();
      original = readFileSync(pageFile(), 'utf8');
      mtime = statSync(pageFile()).mtimeMs;
    });
    after(asDesktop);

    it('holds the markdown file text as the document', async () => {
      expect(await editorText()).toBe(original);
      expect(original).toBe(largePageMarkdown());
    });

    it('walks the caret through links, a table, a task and code, then leaves: nothing is saved', async () => {
      const spots = ['[link](', '| row |', '- [ ] open task', 'const answer', '**bold**', '[index](cerbo'];
      for (const spot of spots) {
        const at = original.indexOf(spot);
        expect(at).toBeGreaterThan(0);
        await setCaret(at);
        await browser.keys('ArrowRight');
        await browser.keys('ArrowRight');
        await browser.keys('ArrowDown');
        await browser.keys('End');
        await browser.keys('Home');
        await browser.keys('ArrowLeft');
      }
      expect((await caret()).from).toBeGreaterThanOrEqual(0);
      await browser.keys('Escape');
      await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
      await browser.pause(SAVE_WAIT_MS);
      expect(readFileSync(pageFile(), 'utf8')).toBe(original);
      expect(statSync(pageFile()).mtimeMs).toBe(mtime);
    });

    it('changing one word changes only that word in page.md', async () => {
      await blurActive();
      await browser.keys('i');
      await $('.page-editor.write-mode').waitForExist({ timeout: 10_000 });
      await editorInput().waitForDisplayed({ timeout: 10_000 });
      await focusEditor();
      const from = original.indexOf('italic');
      expect(from).toBeGreaterThan(0);
      await setCaret(from, from + 'italic'.length);
      await typeInEditor('slanted');
      const expected = original.slice(0, from) + 'slanted' + original.slice(from + 'italic'.length);
      await browser.waitUntil(async () => (await editorText()) === expected, { timeout: 5_000 });
      await browser.waitUntil(() => readFileSync(pageFile(), 'utf8') !== original, { timeout: 15_000, timeoutMsg: 'page.md did not change' });
      expect(readFileSync(pageFile(), 'utf8')).toBe(expected);
      // Put it back, so the other size starts from the same file.
      await setCaret(from, from + 'slanted'.length);
      await typeInEditor('italic');
      await browser.waitUntil(() => readFileSync(pageFile(), 'utf8') === original, { timeout: 15_000, timeoutMsg: 'page.md was not restored' });
    });
  });
}
