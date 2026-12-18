import { $, $$, browser, expect } from '@wdio/globals';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { caret, editorInput, editorText, setCaret, setEditorText, shownLines } from '../editor-helpers.ts';

// Task boxes (task 4.6): away from the caret `[ ]` and `[x]` are checkboxes; a
// click flips the mark, one character in page.md, and leaves the caret alone.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const DOC = ['# Tasks 137', '', '- [ ] open task 137', '- [x] done task 137', '', 'last line', ''].join('\n');
const pageFile = () => join(sessionVaultDir(), 'vault', INDEX_UUID, 'page.md');

async function open() {
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
  await asDesktop();
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
  await $('.page-editor').waitForExist({ timeout: 10_000 });
  if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
  await editorInput().waitForDisplayed({ timeout: 10_000 });
  await setEditorText(DOC);
}

const boxes = () => $$('[data-testid="task-box"]');

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`task boxes (${size})`, () => {
    before(async () => {
      await open();
      await resize();
    });
    after(asDesktop);

    it('shows checkboxes instead of the marks away from the caret', async () => {
      await setCaret(DOC.length);
      await browser.waitUntil(async () => (await boxes().length) === 2, { timeout: 5_000, timeoutMsg: 'no task boxes' });
      expect((await shownLines()).map((l) => l.text.trim())).toContain('open task 137');
      const all = await boxes();
      expect(await all[0].isSelected()).toBe(false);
      expect(await all[1].isSelected()).toBe(true);
      await expectOnScreen('[data-testid="task-box"]');
    });

    it('ticks a task: one character changes on disk and the caret stays', async () => {
      const before = await editorText();
      const head = (await caret()).from;
      await (await boxes())[0].click();
      const after = before.replace('- [ ] open', '- [x] open');
      await browser.waitUntil(async () => (await editorText()) === after, { timeout: 5_000, timeoutMsg: 'the editor text did not change' });
      expect((await caret()).from).toBe(head);
      await browser.waitUntil(() => readFileSync(pageFile(), 'utf8') === after, { timeout: 15_000, timeoutMsg: 'page.md did not change' });
      expect(after.length).toBe(before.length);
      let diff = 0;
      for (let i = 0; i < after.length; i++) if (after[i] !== before[i]) diff++;
      expect(diff).toBe(1);
    });

    it('unticks it again', async () => {
      await (await boxes())[0].click();
      await browser.waitUntil(async () => (await editorText()).includes('- [ ] open task 137'), { timeout: 5_000 });
      await browser.waitUntil(() => readFileSync(pageFile(), 'utf8').includes('- [ ] open task 137'), { timeout: 15_000 });
    });

    it('shows the markdown with the caret on the task line', async () => {
      await setCaret(DOC.indexOf('open task'));
      await browser.waitUntil(async () => (await boxes().length) === 1, { timeout: 5_000 });
      expect((await shownLines()).some((l) => l.text === '- [ ] open task 137')).toBe(true);
    });
  });
}
