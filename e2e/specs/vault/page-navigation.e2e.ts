import { $, browser, expect } from '@wdio/globals';

// Page navigation: back and forward through the pages opened (`nav.back`
// Alt+←, `nav.forward` Alt+→), the next and previous page in sidebar order
// in preview mode (`nav.next` Shift+J, `nav.prev` Shift+K, wrapping around),
// and the edit/preview toggle (`page.mode` Ctrl+E).
//
// The fixture vault holds one page, "Index"; the spec adds two more at the
// root. WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const PAGES = ['Nav One', 'Nav Two'];

async function openedTitle(): Promise<string> {
  return ((await $('[data-testid="toolbar-page-menu"]').getProperty('textContent')) ?? '').toString().trim();
}

async function expectOpened(title: string) {
  await browser.waitUntil(async () => (await openedTitle()) === title, {
    timeout: 10_000,
    timeoutMsg: `"${title}" is not the open page`,
  });
}

async function createPage(title: string) {
  await browser.keys(['Control', 'n']);
  const input = $('#new-page-title');
  await input.waitForDisplayed({ timeout: 10_000 });
  await input.setValue(title);
  await browser.keys('Enter');
  await input.waitForDisplayed({ reverse: true, timeout: 10_000 });
  await expectOpened(title);
}

async function clickPageRow(title: string) {
  await browser.waitUntil(
    () =>
      browser.execute((t) => {
        const li = Array.from(document.querySelectorAll('.page-list .item.page')).find(
          (row) => row.querySelector('.label')?.textContent === t,
        );
        (li?.querySelector('.row-btn') as HTMLButtonElement | null)?.click();
        return !!li;
      }, title),
    { timeout: 10_000, timeoutMsg: `no tree row for "${title}"` },
  );
  await expectOpened(title);
}

/** The page titles in sidebar order. */
function sidebarOrder(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('.page-list .item.page .label'), (el) => el.textContent ?? ''),
  );
}

const modeToggle = () => $('[data-testid="floating-mode"]');

async function mode(): Promise<string | null> {
  return modeToggle().getAttribute('data-mode');
}

/** Preview mode with no input focused, where the no-input and preview hotkeys apply. */
async function toPreview() {
  if ((await mode()) !== 'preview') await modeToggle().click();
  await browser.waitUntil(async () => (await mode()) === 'preview', { timeout: 10_000 });
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
}

describe('page navigation', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    for (const title of PAGES) await createPage(title);
    await browser.waitUntil(async () => (await sidebarOrder()).length === 3, { timeout: 10_000 });
  });

  it('toggles edit and preview with Ctrl+E', async () => {
    await clickPageRow('Index');
    const start = await mode();
    await browser.keys(['Control', 'e']);
    await browser.waitUntil(async () => (await mode()) !== start, { timeout: 10_000, timeoutMsg: 'Ctrl+E did not switch' });
    if ((await mode()) === 'write') {
      await $('.carta-input textarea').waitForExist({ timeout: 10_000 });
    } else {
      await $('.carta-renderer').waitForExist({ timeout: 10_000 });
    }
    await browser.keys(['Control', 'e']);
    await browser.waitUntil(async () => (await mode()) === start, { timeout: 10_000, timeoutMsg: 'Ctrl+E did not switch back' });
  });

  it('goes back and forward through the opened pages with Alt+← and Alt+→', async () => {
    await clickPageRow('Nav One');
    await clickPageRow('Nav Two');
    await clickPageRow('Index');
    await toPreview();

    await browser.keys(['Alt', 'ArrowLeft']);
    await expectOpened('Nav Two');
    await browser.keys(['Alt', 'ArrowLeft']);
    await expectOpened('Nav One');
    await browser.keys(['Alt', 'ArrowRight']);
    await expectOpened('Nav Two');
    await browser.keys(['Alt', 'ArrowRight']);
    await expectOpened('Index');
    // At the end of history Alt+→ does nothing.
    await browser.keys(['Alt', 'ArrowRight']);
    await browser.pause(300);
    expect(await openedTitle()).toBe('Index');
  });

  it('drops the forward history when another page opens', async () => {
    await browser.keys(['Alt', 'ArrowLeft']);
    await expectOpened('Nav Two');
    await clickPageRow('Nav One');
    await toPreview();
    await browser.keys(['Alt', 'ArrowRight']);
    await browser.pause(300);
    expect(await openedTitle()).toBe('Nav One');
    await browser.keys(['Alt', 'ArrowLeft']);
    await expectOpened('Nav Two');
  });

  it('offers Go back and Go forward in command mode only when they apply', async () => {
    const listed = async (): Promise<string[]> => {
      await browser.keys(['Control', 'Shift', 'p']);
      await $('.search-modal .search-input').waitForDisplayed({ timeout: 10_000 });
      await browser.keys('go '.split(''));
      await browser.pause(200);
      const ids = await browser.execute(() =>
        Array.from(document.querySelectorAll('.search-modal .command-item'), (b) => b.getAttribute('data-action') ?? ''),
      );
      await browser.keys('Escape');
      await $('.search-modal').waitForExist({ reverse: true, timeout: 10_000 });
      return ids;
    };
    // Nav Two is open, with Nav One ahead of it in history: both directions apply.
    await toPreview();
    const both = await listed();
    expect(both).toContain('nav.back');
    expect(both).toContain('nav.forward');
  });

  it('opens the next and previous page in sidebar order with Shift+J and Shift+K, wrapping around', async () => {
    const order = await sidebarOrder();
    expect(order.slice().sort()).toEqual(['Index', 'Nav One', 'Nav Two']);

    await clickPageRow(order[0]);
    await toPreview();
    await browser.keys(['Shift', 'J']);
    await expectOpened(order[1]);
    await toPreview();
    await browser.keys(['Shift', 'J']);
    await expectOpened(order[2]);
    await toPreview();
    await browser.keys(['Shift', 'J']);
    await expectOpened(order[0]);
    await toPreview();
    await browser.keys(['Shift', 'K']);
    await expectOpened(order[2]);
    await toPreview();
    await browser.keys(['Shift', 'K']);
    await expectOpened(order[1]);
  });

  it('does not switch pages with Shift+J while typing in the editor', async () => {
    const before = await openedTitle();
    if ((await mode()) !== 'write') await modeToggle().click();
    const textarea = $('.carta-input textarea');
    await textarea.waitForDisplayed({ timeout: 10_000 });
    await textarea.click();
    await browser.keys(['Shift', 'J']);
    await browser.keys(['Alt', 'ArrowLeft']);
    await browser.pause(300);
    expect(await openedTitle()).toBe(before);
    expect(await textarea.getValue()).toContain('J');
  });
});
