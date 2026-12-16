import { $, $$, browser, expect } from '@wdio/globals';
import { DATABASE_PAGE_UUID } from '../../fixtures/database.ts';

// The database viewer plugin (`src/lib/viewers/database`): a `cerbo:` link to
// a Database object opens it in place of the page editor, one tab per table;
// a `page` cell opens its page, which brings the editor back. The fixture
// (`e2e/fixtures/database.ts`) holds the database "Library" and the page
// "Reading" that links to it.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const viewer = () => $('[data-testid="database-viewer"]');

/** Text of every cell of the shown table, by row (header row first). */
function cells(): Promise<string[][]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[data-testid="database-table"] tr')].map((tr) =>
      [...tr.querySelectorAll('th .col-name, td[role="gridcell"]')].map((c) => (c.textContent ?? '').trim()),
    ),
  );
}

describe('database viewer', () => {
  before(async () => {
    const page = $(`.page-list .item.page[data-uuid="${DATABASE_PAGE_UUID}"] .page-btn`);
    await page.waitForExist({ timeout: 30_000 });
    // At start the app opens its first page itself; clicking before that is
    // done loses the click, so click until "Reading" shows its link.
    await browser.waitUntil(
      async () => {
        if (await $('[data-cerbo-link]').isExisting()) return true;
        await page.click();
        await browser.pause(500);
        return $('[data-cerbo-link]').isExisting();
      },
      { timeout: 20_000, interval: 250, timeoutMsg: 'the page "Reading" never showed its link' },
    );
  });

  it('opens a database from a cerbo: link and shows its first table', async () => {
    await browser.execute(() => document.querySelector<HTMLElement>('[data-cerbo-link]')!.click());
    await viewer().waitForExist({ timeout: 10_000 });
    await $('[data-testid="database-table"]').waitForExist({ timeout: 10_000 });

    const tabs = await browser.execute(() =>
      [...document.querySelectorAll('[data-testid="database-table-tab"]')].map((t) => t.firstChild?.textContent?.trim()),
    );
    expect(tabs).toEqual(['books', 'authors']);
    expect(await cells()).toEqual([
      // The id column is hidden; a ref cell shows its row, a page cell its title.
      ['title', 'author', 'pages', 'notes'],
      ['Solaris, a novel', 'Stanisław Lem', '137', 'Reading'],
      ['The Cyberiad', 'Stanisław Lem', '295', ''],
    ]);
    await expect($('.carta-input textarea')).not.toExist();
    // The toolbar names what is open, not the page the link was in.
    const toolbar = await browser.execute(() => [
      document.querySelector('[data-testid="toolbar-object-type"]')?.textContent?.trim(),
      document.querySelector('[data-testid="toolbar-object-title"]')?.textContent?.trim(),
    ]);
    expect(toolbar).toEqual(['Database', 'Library']);
  });

  it('switches tables', async () => {
    await (await $$('[data-testid="database-table-tab"]'))[1].click();
    await browser.waitUntil(async () => (await cells())[1]?.[0] === 'Stanisław Lem', {
      timeout: 5_000,
      timeoutMsg: 'the authors table never showed',
    });
  });

  it('opens the page of a page cell, which brings the editor back', async () => {
    await (await $$('[data-testid="database-table-tab"]'))[0].click();
    await $('[data-testid="database-table"] .link').waitForExist({ timeout: 5_000 });
    await browser.execute(() => document.querySelector<HTMLElement>('[data-testid="database-table"] .link')!.click());
    await viewer().waitForExist({ reverse: true, timeout: 10_000 });
    await $('[data-cerbo-link]').waitForExist({ timeout: 10_000 });
  });
});
