import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone } from '../phone.ts';
import { caret, clickShownChar, editorInput, editorText, focusEditor, setCaret, setEditorText, shownLines } from '../editor-helpers.ts';

// Caret movement across hidden marks (task 4.2): arrows, Home/End and a click
// on styled text act on the shown text, the markdown is revealed under the caret.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const DOC = ['## Section 137', '', 'see [site](https://x.test) now', '', '**bold** end', ''].join('\n');
const LINK_FROM = DOC.indexOf('[site]');
const LINK_TO = DOC.indexOf(' now');

async function open() {
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
  await asDesktop();
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
  await $('.page-editor').waitForExist({ timeout: 10_000 });
  if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
  await editorInput().waitForDisplayed({ timeout: 10_000 });
  await setEditorText(DOC);
}

const head = async () => (await caret()).from;
const lineWith = async (part: string) => (await shownLines()).find((l) => l.text.includes(part))?.text;

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`caret over hidden marks (${size})`, () => {
    before(async () => {
      await open();
      await resize();
    });
    after(asDesktop);

    it('walks into a link: the markdown shows and the caret goes character by character', async () => {
      await setCaret(LINK_FROM - 1);
      await focusEditor();
      await browser.waitUntil(async () => (await lineWith('now')) === 'see site now');
      await browser.keys('ArrowRight');
      expect(await head()).toBe(LINK_FROM);
      await browser.waitUntil(async () => (await lineWith('now')) === 'see [site](https://x.test) now');
      await browser.keys('ArrowRight');
      expect(await head()).toBe(LINK_FROM + 1);
      await browser.keys('ArrowRight');
      expect(await head()).toBe(LINK_FROM + 2);
      for (let i = 0; i < 4; i++) await browser.keys('ArrowRight');
      expect(await head()).toBe(LINK_FROM + 6);
      expect(await lineWith('now')).toBe('see [site](https://x.test) now');
    });

    it('walks out of the link on the right: it hides again', async () => {
      await setCaret(LINK_TO - 1);
      await browser.keys('ArrowRight');
      await browser.keys('ArrowRight');
      expect(await head()).toBe(LINK_TO + 1);
      await browser.waitUntil(async () => (await lineWith('now')) === 'see site now');
    });

    it('Home and End move to the line ends and reveal what they touch', async () => {
      const boldStart = DOC.indexOf('**bold**');
      await setCaret(boldStart + 3);
      await browser.keys('Home');
      expect(await head()).toBe(boldStart);
      await browser.waitUntil(async () => (await lineWith('end')) === '**bold** end');
      await browser.keys('End');
      expect(await head()).toBe(boldStart + '**bold** end'.length);
      await browser.waitUntil(async () => (await lineWith('end')) === 'bold end');
    });

    it('a click on the fourth character of a heading lands after it in the markdown', async () => {
      await setCaret(DOC.length);
      await browser.waitUntil(async () => (await shownLines())[0]?.text === 'Section 137');
      await clickShownChar(0, 3);
      await browser.waitUntil(async () => (await head()) === 3 + 4, { timeoutMsg: `caret at ${await head()}` });
      expect((await shownLines())[0].text).toBe('## Section 137');
      expect(await editorText()).toBe(DOC);
    });
  });
}
