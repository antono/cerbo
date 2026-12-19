import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { editorInput, setCaret, setEditorText, shownLines } from '../editor-helpers.ts';

// Live preview (task 4.1): away from the caret the Write mode hides markdown
// marks and styles the text; with the caret on the element they come back.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const DOC = [
  '## Section 137', // 0
  '',
  'a **bold** word and a [site](https://x.test) here',
  '',
  '> quoted 137',
  '',
  '- item 137',
  '',
  '```ts',
  'const a = 137;',
  '```',
  '',
  'last line',
  '',
].join('\n');

async function open() {
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
  await asDesktop();
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
  await $('.page-editor').waitForExist({ timeout: 10_000 });
  if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
  await editorInput().waitForDisplayed({ timeout: 10_000 });
  await setEditorText(DOC);
}

const textOf = async (kind: string) => (await shownLines()).find((l) => l.kind === kind)?.text;
const lineWith = async (part: string) => (await shownLines()).find((l) => l.text.includes(part))?.text;

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`live preview (${size})`, () => {
    before(async () => {
      await open();
      await resize();
    });
    after(asDesktop);

    it('shows a heading without its hashes away from the caret', async () => {
      await setCaret(DOC.length);
      await browser.waitUntil(async () => (await textOf('h2')) === 'Section 137', { timeout: 5_000, timeoutMsg: 'heading still shows its marks' });
    });

    it('shows the hashes with the caret on the heading line', async () => {
      await setCaret(5);
      await browser.waitUntil(async () => (await lineWith('Section 137')) === '## Section 137', { timeout: 5_000 });
      expect(await textOf('h2')).toBeUndefined();
    });

    it('hides emphasis marks and the link syntax, and reveals only the touched element', async () => {
      await setCaret(DOC.length);
      await browser.waitUntil(async () => (await lineWith('word')) === 'a bold word and a site here', { timeout: 5_000 });
      await setCaret(DOC.indexOf('bold') + 1);
      await browser.waitUntil(async () => (await lineWith('word')) === 'a **bold** word and a site here', { timeout: 5_000 });
      await setCaret(DOC.indexOf('ite'));
      await browser.waitUntil(async () => (await lineWith('word')) === 'a bold word and a [site](https://x.test) here', { timeout: 5_000 });
    });

    it('hides the quote mark, shows a bullet and hides the code fences', async () => {
      await setCaret(DOC.length);
      await browser.waitUntil(async () => (await textOf('quote')) === 'quoted 137', { timeout: 5_000 });
      expect(await lineWith('item 137')).toBe('• item 137');
      const lines = await shownLines();
      expect(lines.filter((l) => l.kind === 'fence').map((l) => l.text)).toEqual(['', '']);
      expect(lines.find((l) => l.kind === 'code')?.text).toBe('const a = 137;');
    });

    it('shows the fence lines with the caret inside the code block', async () => {
      await setCaret(DOC.indexOf('const') + 3);
      await browser.waitUntil(async () => (await shownLines()).some((l) => l.text === '```ts'), { timeout: 5_000 });
    });

    it('keeps the content reachable on screen', async () => {
      await expectOnScreen('[data-testid="page-editor-input"]');
    });
  });
}
