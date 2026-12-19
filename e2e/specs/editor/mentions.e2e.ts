import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { editorInput, setCaret, setEditorText, shownLines } from '../editor-helpers.ts';

// Mentions in the Write mode (task 4.4): `[Berlin]{schema:Place}` is shown as
// the styled text `Berlin` away from the caret and as markdown with it.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const DOC = ['# Index', '', 'Trip to [Berlin]{schema:Place} soon.', '', 'Odd [Zed]{nope:Thing} here.', '', 'last', ''].join('\n');

const lineWith = async (part: string) => (await shownLines()).find((l) => l.text.includes(part))?.text;
const mentionSpans = () =>
  browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="page-editor-input"] .cm-lp-mention'), (el) => ({
      text: el.textContent ?? '',
      type: el.getAttribute('data-mention-type') ?? '',
      unresolved: el.classList.contains('unresolved'),
    })),
  );

describe('mentions in the editor', () => {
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

      it('shows Berlin styled, without the brackets and the type, away from the caret', async () => {
        await browser.waitUntil(async () => (await lineWith('Trip')) === 'Trip to Berlin soon.', { timeout: 5_000, timeoutMsg: 'mention syntax still shown' });
        expect(await mentionSpans()).toContainEqual({ text: 'Berlin', type: 'schema:Place', unresolved: false });
      });

      it('marks an unknown prefix as unresolved', async () => {
        expect(await lineWith('Odd')).toBe('Odd Zed here.');
        expect(await mentionSpans()).toContainEqual({ text: 'Zed', type: 'nope:Thing', unresolved: true });
      });

      it('shows the whole markdown with the caret in the mention', async () => {
        await setCaret(DOC.indexOf('Berlin') + 2);
        await browser.waitUntil(async () => (await lineWith('Trip')) === 'Trip to [Berlin]{schema:Place} soon.', { timeout: 5_000 });
        await setCaret(DOC.length);
      });

      it('keeps the editor on screen', async () => {
        await expectOnScreen('[data-testid="page-editor-input"]');
      });
    });
  }
});
