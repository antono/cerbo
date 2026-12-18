import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone } from '../phone.ts';
import { editorInput, focusEditor, preview, selectAllInEditor, typeInEditor } from '../editor-helpers.ts';

// A double click on the rendered page enters write mode, like `i`; a double
// click on a link does not. Run on the desktop and the phone layout.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';

/** Open Index from the sidebar (desktop layout), then take the size under test. */
async function openIndexInPreview(resize: () => Promise<void>) {
  await asDesktop();
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
  // Write mode has no preview in the DOM: wait for the editor, not the preview.
  await $('.page-editor').waitForExist({ timeout: 10_000 });
  if (await $('.page-editor.write-mode').isExisting()) {
    // Esc leaves write mode from the focused textarea.
    await focusEditor();
    await browser.keys('Escape');
    await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
  }
  await preview().waitForExist({ timeout: 10_000 });
  await resize();
}

/**
 * Double-click the first rendered element matching `selector`. WebKitWebDriver
 * cannot run a double-click action ("move target out of bounds"), so the
 * event is dispatched as the browser would. Returns false when none matches.
 */
function dblclickRendered(selector: string) {
  return browser.execute((s) => {
    const el = document.querySelector(`[data-testid="page-preview"] ${s}`);
    if (!el) return false;
    el.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true, detail: 2 }));
    return true;
  }, selector);
}

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`double click on a page (${size})`, () => {
    before(async () => {
      await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
      // The preview adds no link of its own to a heading, so the page holds one.
      await asDesktop();
      await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
      await $('.page-editor').waitForExist({ timeout: 10_000 });
      if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
      await editorInput().waitForDisplayed({ timeout: 10_000 });
      await selectAllInEditor();
      await typeInEditor('# Index\n\nSee [the site](https://example.com) for more.\n');
    });
    after(asDesktop);

    it('enters write mode on text', async () => {
      await openIndexInPreview(resize);
      expect(await dblclickRendered('h1, p')).toBe(true);
      await $('.page-editor.write-mode').waitForExist({ timeout: 10_000 });
      await expect(editorInput()).toBeDisplayed();
      await browser.keys('Escape');
      await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
    });

    it('leaves a link alone', async () => {
      await openIndexInPreview(resize);
      expect(await dblclickRendered('p a')).toBe(true);
      await browser.pause(300);
      await expect($('.page-editor.write-mode')).not.toExist();
    });
  });
}
