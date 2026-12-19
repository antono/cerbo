import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { editorInput, setCaret, setEditorText, shownLines } from '../editor-helpers.ts';

// Table block widgets in the Write mode (task 4.7): away from the caret a table
// is a grid without pipes; with the caret inside, its markdown is shown.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const DOC = ['# Index', '', '| Name | Age |', '| --- | --- |', '| Ada 137 | 36 |', '', 'last line', ''].join('\n');

const grid = () =>
  browser.execute(() => {
    const table = document.querySelector<HTMLTableElement>('[data-testid="page-editor-input"] .cm-lp-table table');
    if (!table) return null;
    return {
      cells: Array.from(table.querySelectorAll('th, td'), (c) => (c.textContent ?? '').trim()),
      text: table.textContent ?? '',
    };
  });
const shown = async () => (await shownLines()).map((l) => l.text);

describe('table widgets in the editor', () => {
  before(async () => {
    await asDesktop();
    await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
    await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
    await $('.page-editor').waitForExist({ timeout: 10_000 });
    if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
    await editorInput().waitForDisplayed({ timeout: 10_000 });
    await setEditorText(DOC);
    await setCaret(DOC.length);
  });
  after(asDesktop);

  for (const [size, resize] of [
    ['desktop', asDesktop],
    ['phone', asPhone],
  ] as const) {
    describe(size, () => {
      before(resize);

      it('shows a grid without pipes with the caret outside the table', async () => {
        await setCaret(DOC.length);
        await browser.waitUntil(async () => (await grid()) !== null, { timeout: 5_000, timeoutMsg: 'no table grid' });
        const g = (await grid())!;
        expect(g.cells).toEqual(['Name', 'Age', 'Ada 137', '36']);
        expect(g.text).not.toContain('|');
        expect(g.text).not.toContain('---');
        const lines = await shown();
        expect(lines.some((l) => l.includes('|'))).toBe(false);
        await expectOnScreen('[data-testid="editor-table"]');
      });

      it('shows the markdown once the caret enters the table', async () => {
        await setCaret(DOC.indexOf('Ada'));
        await browser.waitUntil(async () => (await grid()) === null, { timeout: 5_000, timeoutMsg: 'grid still shown' });
        const lines = await shown();
        expect(lines).toContain('| Name | Age |');
        expect(lines).toContain('| --- | --- |');
        expect(lines).toContain('| Ada 137 | 36 |');
      });

      it('draws the grid again when the caret leaves', async () => {
        await setCaret(DOC.length);
        await browser.waitUntil(async () => (await grid()) !== null, { timeout: 5_000 });
      });

      it('moves the caret into the table when the grid is clicked', async () => {
        await $('[data-testid="editor-table"]').click();
        await browser.waitUntil(async () => (await grid()) === null, { timeout: 5_000, timeoutMsg: 'click did not reveal the markdown' });
        expect(await shown()).toContain('| Name | Age |');
        await setCaret(DOC.length);
      });

      it('keeps the editor on screen', async () => {
        await expectOnScreen('[data-testid="page-editor-input"]');
      });
    });
  }
});
