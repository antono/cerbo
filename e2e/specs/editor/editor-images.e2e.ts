import { $, browser, expect } from '@wdio/globals';
import { IMAGE_UUID } from '../../fixtures/attachments.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { editorInput, setCaret, setEditorText, shownLines } from '../editor-helpers.ts';

// Image block widgets in the Write mode (task 4.5): an attachment image is
// shown as a picture below its markdown line, in place of the line when the
// caret is elsewhere.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const IMAGE_LINE = `![plan](cerbo:///${IMAGE_UUID})`;
const DOC = ['# Index', '', IMAGE_LINE, '', 'last line', ''].join('\n');

const pictures = () =>
  browser.execute(() =>
    Array.from(document.querySelectorAll<HTMLImageElement>('[data-testid="page-editor-input"] .cm-lp-image img'), (img) => ({
      src: img.getAttribute('src') ?? '',
      loaded: img.complete && img.naturalWidth > 0,
      top: img.getBoundingClientRect().top,
    })),
  );
const lineTop = (part: string) =>
  browser.execute((p) => {
    const line = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="page-editor-input"] .cm-line')).find((l) => (l.textContent ?? '').includes(p));
    return line ? line.getBoundingClientRect().top : null;
  }, part);
const shown = async () => (await shownLines()).map((l) => l.text);

describe('image widgets in the editor', () => {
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

      it('shows the attachment image in place of its line with the caret elsewhere', async () => {
        await setCaret(DOC.length);
        await browser.waitUntil(async () => (await pictures()).some((p) => p.loaded), { timeout: 10_000, timeoutMsg: 'no loaded picture' });
        const [pic] = await pictures();
        expect(pic.src).not.toContain('cerbo:');
        expect(await shown()).not.toContain(IMAGE_LINE);
      });

      it('shows the markdown with the picture below it with the caret on the line', async () => {
        await setCaret(DOC.indexOf('![plan]') + 4);
        await browser.waitUntil(async () => (await shown()).includes(IMAGE_LINE), { timeout: 5_000, timeoutMsg: 'markdown not shown' });
        await browser.waitUntil(async () => (await pictures()).some((p) => p.loaded), { timeout: 10_000 });
        const [pic] = await pictures();
        const top = await lineTop('![plan]');
        expect(top).not.toBeNull();
        expect(pic.top).toBeGreaterThan(top as number);
        await setCaret(DOC.length);
      });

      it('keeps the editor on screen', async () => {
        await expectOnScreen('[data-testid="page-editor-input"]');
      });
    });
  }
});
