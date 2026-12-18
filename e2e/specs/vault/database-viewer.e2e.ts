import { $, $$, browser, expect } from '@wdio/globals';
import { DATABASE_PAGE_UUID } from '../../fixtures/database.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { editorInput } from '../editor-helpers.ts';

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
    await expect(editorInput()).not.toExist();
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

  // The right panel shows the tabs a database has (`rightPanels` of its
  // kind): Links, Agent and History; no attachments or outline.
  const tabIds = () =>
    browser.execute(() =>
      [...document.querySelectorAll('[data-testid="right-tabs"] [role="tab"]')].map((t) =>
        t.id.replace('right-tab-', ''),
      ),
    );

  it("shows the right panel with the database's tabs", async () => {
    const docked = $('aside.right-panels [data-testid="right-sidebar-panel"]');
    if (!(await docked.isExisting())) await $('[data-testid="toolbar-right-panel"]').click();
    await docked.waitForExist({ timeout: 5_000 });
    expect(await tabIds()).toEqual(['links', 'agent', 'history']);

    // Links: the page "Reading" links here; similar notes are for pages only.
    await browser.execute(() => document.querySelector<HTMLElement>('#right-tab-links')!.click());
    await browser.waitUntil(
      () =>
        browser.execute(
          () => document.querySelector('[data-testid="backlinks-section"]')?.textContent?.includes('Reading') ?? false,
        ),
      { timeout: 15_000, timeoutMsg: 'the backlinks never listed "Reading"' },
    );
    await expect($('[data-testid="right-panel-links"] .similar-section')).not.toExist();

    // Agent: its chat, with the database as the open object in the context.
    await browser.execute(() => document.querySelector<HTMLElement>('#right-tab-agent')!.click());
    await $('[data-testid="right-sidebar-panel"][data-selected-tab="agent"]').waitForExist({ timeout: 5_000 });
    await expect($('[data-testid="agent-panel"]')).toExist();

    await browser.execute(() => document.querySelector<HTMLElement>('#right-tab-history')!.click());
    await $('[data-testid="history-panel"]').waitForExist({ timeout: 5_000 });
    // The database is still open: the panel did not swap the viewer out.
    await expect(viewer()).toExist();
  });

  it('shows the same tabs in the phone sheet, Agent reachable', async () => {
    await asPhone();
    try {
      await browser.execute(() => document.querySelector<HTMLElement>('[data-testid="toolbar-more"]')!.click());
      const entry = $('.row-menu .menu-item[data-action="panel.right"]');
      await entry.waitForExist({ timeout: 5_000 });
      await browser.execute(() =>
        document.querySelector<HTMLElement>('.row-menu .menu-item[data-action="panel.right"]')!.click(),
      );
      await $('[data-testid="right-panel-sheet"]').waitForExist({ timeout: 5_000 });
      expect(await tabIds()).toEqual(['links', 'agent', 'history']);
      await expectOnScreen('[data-testid="right-panel-sheet"] #right-tab-agent');
      await browser.execute(() => document.querySelector<HTMLElement>('#right-tab-agent')!.click());
      await $('[data-testid="right-sidebar-panel"][data-selected-tab="agent"]').waitForExist({ timeout: 5_000 });
      await expectOnScreen('[data-testid="right-panel-sheet"] [data-testid="agent-panel"]');
      await browser.execute(() => document.querySelector<HTMLElement>('[data-testid="overlay-backdrop"]')?.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
    } finally {
      await asDesktop();
    }
  });

  it('opens the page of a page cell, which brings the editor back', async () => {
    await (await $$('[data-testid="database-table-tab"]'))[0].click();
    await $('[data-testid="database-table"] .link').waitForExist({ timeout: 5_000 });
    await browser.execute(() => document.querySelector<HTMLElement>('[data-testid="database-table"] .link')!.click());
    await viewer().waitForExist({ reverse: true, timeout: 10_000 });
    await $('[data-cerbo-link]').waitForExist({ timeout: 10_000 });
  });

  // Search finds every object type, not pages only: the database by its title.
  async function searchFor(text: string) {
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
    await browser.keys(['Control', 'p']);
    await $('.search-modal .search-input').waitForDisplayed({ timeout: 10_000 });
    for (const ch of text) await browser.keys(ch);
    await browser.waitUntil(
      () =>
        browser.execute(
          () => document.querySelector('.search-modal .result-item .result-title')?.textContent === 'Library',
        ),
      { timeout: 10_000, timeoutMsg: 'search never listed the database "Library"' },
    );
  }

  for (const size of ['desktop', 'phone'] as const) {
    it(`finds a database in search and opens it in its viewer (${size})`, async () => {
      if (size === 'phone') await asPhone();
      try {
        await viewer().waitForExist({ reverse: true, timeout: 10_000 });
        await searchFor('libr');
        const hit = await browser.execute(() => {
          const item = document.querySelector('.search-modal .result-item')!;
          return [item.getAttribute('data-object-type'), item.querySelector('.result-type')?.textContent?.trim()];
        });
        expect(hit).toEqual(['Database', 'Database']);
        if (size === 'phone') await expectOnScreen('.search-modal .result-item');
        await browser.keys('Enter');
        await viewer().waitForExist({ timeout: 10_000 });
        await expect($('.search-modal')).not.toExist();
        // Back to the page, for the next run.
        await browser.execute(() => document.querySelector<HTMLElement>('[data-testid="database-table"] .link')?.click());
        await viewer().waitForExist({ reverse: true, timeout: 10_000 });
      } finally {
        if (size === 'phone') await asDesktop();
      }
    });
  }
});
