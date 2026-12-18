import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { blurActive, caret, editorFocused, editorInput, editorText, preview, setCaret, setEditorText, typeInEditor } from '../editor-helpers.ts';

// The Write mode is a CodeMirror editor (task 3.2): the page text is the
// editor's document, typing saves it, Esc leaves for the preview, `i` comes
// back. Run on the desktop and the phone layout.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const MARKER = 'write-mode-marker-137';

async function openIndexInWrite() {
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
  await asDesktop();
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
  await $('.page-editor').waitForExist({ timeout: 10_000 });
  if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
  await editorInput().waitForDisplayed({ timeout: 10_000 });
}

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`Write mode (${size})`, () => {
    before(async () => {
      await openIndexInWrite();
      await setEditorText('# Index\n\nfirst line\n');
      await browser.pause(1_500);
      await resize();
    });
    after(asDesktop);

    it('shows the page text in an editable, reachable input', async () => {
      expect(await editorText()).toBe('# Index\n\nfirst line\n');
      expect(await editorInput().getAttribute('contenteditable')).toBe('true');
      await expectOnScreen('[data-testid="page-editor-input"]');
      expect(await $('[data-testid="page-editor-scroller"]').isExisting()).toBe(true);
    });

    it('types at the caret and keeps the caret after the text', async () => {
      await setCaret('# Index\n\nfirst line\n'.length);
      await typeInEditor(MARKER);
      expect(await editorText()).toBe(`# Index\n\nfirst line\n${MARKER}`);
      const { from, to } = await caret();
      expect(from).toBe(to);
      expect(from).toBe(`# Index\n\nfirst line\n${MARKER}`.length);
      expect(await editorFocused()).toBe(true);
    });

    it('undoes the typing with Ctrl+Z', async () => {
      await browser.keys(['Control', 'z']);
      await browser.waitUntil(async () => !(await editorText()).includes(MARKER), { timeout: 5_000 });
      await browser.keys(['Control', 'Shift', 'z']);
      await browser.waitUntil(async () => (await editorText()).includes(MARKER), { timeout: 5_000 });
    });

    it('autosaves: the preview of the reopened page shows the edit', async () => {
      // Let the autosave (800 ms) land, then leave write mode and come back.
      await browser.pause(1_500);
      await browser.keys('Escape');
      await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
      await preview().waitForExist({ timeout: 10_000 });
      expect(await preview().getText()).toContain(MARKER);
    });

    it('comes back with i and leaves with Escape', async () => {
      await blurActive();
      await browser.keys('i');
      await $('.page-editor.write-mode').waitForExist({ timeout: 10_000 });
      await editorInput().waitForDisplayed({ timeout: 10_000 });
      expect(await editorText()).toContain(MARKER);
      await browser.keys('Escape');
      await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
    });

    it('keeps the undo history across Esc and i', async () => {
      await blurActive();
      await browser.keys('i');
      await $('.page-editor.write-mode').waitForExist({ timeout: 10_000 });
      await editorInput().waitForDisplayed({ timeout: 10_000 });
      expect(await editorText()).toContain(MARKER);
      await browser.keys(['Control', 'z']);
      await browser.waitUntil(async () => !(await editorText()).includes(MARKER), { timeout: 5_000 });
    });

    it('colours a fenced ts block in more than one colour', async () => {
      const doc = '# Code\n\n```ts\nconst x = \'a\'; // c\n```\n';
      await setEditorText(doc);
      await setCaret(0);
      await browser.waitUntil(
        async () =>
          (await browser.execute(() => {
            const colours = new Set<string>();
            document.querySelectorAll('.cm-content .cm-line span').forEach((el) => colours.add(getComputedStyle(el).color));
            return colours.size;
          })) > 2,
        { timeout: 5_000, timeoutMsg: 'the code block has one colour' },
      );
    });
  });
}
