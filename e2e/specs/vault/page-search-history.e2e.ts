import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, expectOnScreen, expectScrollsToEnd } from '../phone.ts';
import { createPage } from './new-page-helpers.ts';

// The search box's ranking, history and Text mode (change
// `page-search-text-mode-and-history`): title matches ordered by how well they
// match, the empty box opening on what was opened from search, "Clear search
// history", and Text mode (`?`) finding a page by its text. Run at desktop
// and phone size.

const searchInput = () => $('.search-modal .search-input');
const searchModal = () => $('.search-modal');
const byTestId = (id: string) => $(`[data-testid="${id}"]`);

type Invoke = { __TAURI_INTERNALS__: { invoke: (c: string, a?: unknown) => Promise<unknown> } };

function resultTitles(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('.search-modal .result-item .result-title'), (el) => el.textContent ?? ''),
  );
}

const selectedTitle = () =>
  browser.execute(() => document.querySelector('.search-modal .result-item.selected .result-title')?.textContent ?? null);

const openedTitle = () => browser.execute(() => document.title.split(' — ')[0].trim());

async function expectOpened(title: string) {
  await browser.waitUntil(async () => (await openedTitle()) === title, {
    timeout: 10_000,
    timeoutMsg: `"${title}" is not the open page`,
  });
}

async function openSearch() {
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys(['Control', 'p']);
  await searchInput().waitForDisplayed({ timeout: 10_000 });
}

/**
 * Type `text` into the search box. WebKitWebDriver drops repeated letters
 * from `browser.keys`, so set the value the way typing does.
 */
async function typeQuery(text: string) {
  await browser.execute((t) => {
    const input = document.querySelector('.search-modal .search-input') as HTMLInputElement;
    input.value = t;
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }, text);
  await expect(searchInput()).toHaveValue(text);
}

async function closeSearch() {
  if (await searchModal().isExisting()) {
    await browser.keys('Escape');
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
  }
}

async function waitForTitles(expected: string[], message: string) {
  await browser.waitUntil(async () => (await resultTitles()).join('|') === expected.join('|'), {
    timeout: 15_000,
    timeoutMsg: `${message}: got ${JSON.stringify(await resultTitles())}`,
  });
}

/** Open `title` from the search box, typing its full title. */
async function openFromSearch(title: string) {
  await openSearch();
  await typeQuery(title);
  await browser.waitUntil(async () => (await resultTitles())[0] === title, { timeout: 10_000 });
  await browser.keys('Enter');
  await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
  await expectOpened(title);
}

/** The history as the backend ranks it. */
const historyUuids = () =>
  browser.execute(async () => {
    const t = (window as unknown as Invoke).__TAURI_INTERNALS__;
    return ((await t.invoke('search_history_read')) as { uuid: string }[]).map((e) => e.uuid);
  });

const uuidOf = (title: string) =>
  browser.execute(
    (t) =>
      Array.from(document.querySelectorAll('.page-list .item.page'))
        .find((row) => row.querySelector('.label')?.textContent === t)
        ?.getAttribute('data-uuid') ?? '',
    title,
  );

async function runClearHistory() {
  await openSearch();
  await typeQuery('>clear search');
  await browser.waitUntil(
    () => browser.execute(() => !!document.querySelector('.search-modal [data-action="search.clearHistory"]')),
    { timeout: 10_000, timeoutMsg: 'Clear search history is not listed' },
  );
  await browser.keys('Enter');
  await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
  await browser.waitUntil(async () => (await historyUuids()).length === 0, {
    timeout: 10_000,
    timeoutMsg: 'the search history was not cleared',
  });
}

describe('page search ranking, history and Text mode', () => {
  before(async function () {
    this.timeout(120_000);
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    for (const title of ['My notebooks', 'Notebook', 'Ёлка', 'Week 12', 'Rank Gamma']) await createPage(title);
    // Give "Week 12" a text its title does not hint at, while another page is open.
    const week = await uuidOf('Week 12');
    expect(week).toMatch(/^[0-9a-f-]{36}$/);
    await browser.execute(async (uuid) => {
      const t = (window as unknown as Invoke).__TAURI_INTERNALS__;
      await t.invoke('page_write', { uuid, content: '# Week 12\n\n## House\n\nThe boiler was serviced on Monday.\n' });
    }, week);
    await runClearHistory();
  });

  afterEach(async () => {
    await closeSearch();
  });

  it('lists the start of a title before a match inside it', async () => {
    await openSearch();
    await typeQuery('notebook');
    await waitForTitles(['Notebook', 'My notebooks'], 'expected the start of the title first');
  });

  it('finds ё by е', async () => {
    await openSearch();
    await typeQuery('елк');
    await waitForTitles(['Ёлка'], 'expected Ёлка for елк');
  });

  it('opens the box on the pages opened from search, most often first, selected', async () => {
    await openFromSearch('Rank Gamma');
    await openFromSearch('Notebook');
    await openFromSearch('Notebook');
    const notebook = await uuidOf('Notebook');
    await browser.waitUntil(async () => (await historyUuids())[0] === notebook, {
      timeout: 10_000,
      timeoutMsg: 'Notebook is not first in the history',
    });
    await openSearch();
    await browser.waitUntil(async () => (await resultTitles()).slice(0, 2).join('|') === 'Notebook|Rank Gamma', {
      timeout: 10_000,
      timeoutMsg: `expected the history first: ${JSON.stringify(await resultTitles())}`,
    });
    expect(await selectedTitle()).toBe('Notebook');
  });

  it('forgets the history with Clear search history', async () => {
    await runClearHistory();
    await openSearch();
    await browser.waitUntil(async () => (await resultTitles()).length > 0, { timeout: 10_000 });
    // No history first any more: the pages come in vault order again.
    expect((await resultTitles()).slice(0, 2).join('|')).not.toBe('Notebook|Rank Gamma');
  });

  it('finds a page by its text in Text mode, with its section and snippet', async () => {
    await openSearch();
    await typeQuery('?boiler serviced');
    await expect(searchInput()).toHaveAttribute('aria-label', 'Search text');
    await waitForTitles(['Week 12'], 'expected Week 12 for its text');
    const strong = await browser.execute(() =>
      Array.from(document.querySelectorAll('.search-modal [data-testid="search-result-snippet"] strong'), (el) => el.textContent),
    );
    expect(strong).toEqual(['boiler', 'serviced']);
    await browser.keys('Enter');
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
    await expectOpened('Week 12');
    // The fixture vault has no embeddings: word hits and a note saying so.
  });

  it('says when only words were searched', async () => {
    await openSearch();
    await typeQuery('?boiler');
    await byTestId('search-text-note').waitForDisplayed({ timeout: 15_000 });
  });

  it('keeps the text when switching modes with the buttons', async () => {
    await openSearch();
    await typeQuery('boiler');
    await byTestId('search-mode-text').click();
    await expect(searchInput()).toHaveValue('?boiler');
    await waitForTitles(['Week 12'], 'expected the Text hits after switching');
    await byTestId('search-mode-pages').click();
    await expect(searchInput()).toHaveValue('boiler');
  });

  describe('on a phone-sized window', () => {
    before(async () => {
      await asPhone();
    });
    after(async () => {
      await closeSearch();
      await asDesktop();
    });

    it('reaches the mode buttons and the Text hits, and opens one with a tap', async () => {
      await openSearch();
      for (const id of ['search-mode-pages', 'search-mode-text', 'search-mode-commands']) {
        await expectOnScreen(`[data-testid="${id}"]`);
      }
      await byTestId('search-mode-text').click();
      await typeQuery('?boiler');
      await waitForTitles(['Week 12'], 'expected Week 12 on the phone');
      await expectOnScreen('.search-modal .result-item');
      await expectScrollsToEnd('.search-modal .results');
      await $('.search-modal .result-item').click();
      await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
      await expectOpened('Week 12');
    });
  });
});
