import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone } from '../phone.ts';
import { editorInput, setCaret, setEditorText } from '../editor-helpers.ts';

// A web link never loads in place of the app. The table of the Write mode
// draws real links that no view handles; a click on one must leave the app
// where it is (and, being a plain click in the Write mode, open nothing).

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const LINK = '[data-testid="editor-table"] a';
const BODY = ['Intro', '', '| video |', '|---|', '| [watch](https://www.youtube.com/watch?v=137) |', '', 'Outro', ''].join('\n');

async function clickLinkAndStay() {
  await setCaret(0);
  await $(LINK).waitForExist({ timeout: 10_000, timeoutMsg: 'the table drew no link' });
  const before = await browser.getUrl();
  // The click event itself: a WebDriver click starts with a mousedown, which
  // turns the table back into its markdown before the click lands.
  const prevented = await browser.execute((selector) => {
    const ev = new MouseEvent('click', { bubbles: true, cancelable: true });
    document.querySelector(selector)!.dispatchEvent(ev);
    return ev.defaultPrevented;
  }, LINK);
  expect(prevented).toBe(true);
  await browser.pause(500);
  expect(await browser.getUrl()).toBe(before);
  await expect(editorInput()).toExist();
}

describe('web links in the Write mode', () => {
  before(async () => {
    await asDesktop();
    await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
    await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).click();
    await $('.page-editor').waitForExist({ timeout: 10_000 });
    if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
    await editorInput().waitForDisplayed({ timeout: 10_000 });
    await setEditorText(BODY);
  });

  after(asDesktop);

  it('keep the app in its window on the desktop', async () => {
    await asDesktop();
    await clickLinkAndStay();
  });

  it('keep the app in its window on a phone', async () => {
    await asPhone();
    await clickLinkAndStay();
  });
});
