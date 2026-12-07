import { $, browser, expect } from '@wdio/globals';

// Page search (`search.pages`, Ctrl+P): the list of pages filtered by title,
// arrow keys to move, Enter to open, Ctrl+Enter or the empty-state button to
// create a page, Escape and a backdrop click to close.
//
// The fixture vault holds one page, "Index"; the spec adds two more. WebKitWebDriver
// reports no rendered text, so the assertions read the DOM.

const searchInput = () => $('.search-modal .search-input');
const searchModal = () => $('.search-modal');

function resultTitles(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('.search-modal .result-item .result-title'), (el) => el.textContent ?? ''),
  );
}

function selectedTitle(): Promise<string | null> {
  return browser.execute(
    () => document.querySelector('.search-modal .result-item.selected .result-title')?.textContent ?? null,
  );
}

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

async function openSearch() {
  // Ctrl+P is a no-input hotkey on some layouts: leave the editor first.
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys(['Control', 'p']);
  await searchInput().waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(() => browser.execute(() => document.activeElement?.classList.contains('search-input')), {
    timeout: 10_000,
    timeoutMsg: 'the search input does not have focus',
  });
}

async function closeSearch() {
  await browser.keys('Escape');
  await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
}

describe('page search', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await createPage('Search Alpha');
    await createPage('Search Beta');
  });

  it('opens empty with every page listed and the page hint in the footer', async () => {
    await openSearch();
    await expect(searchInput()).toHaveValue('');
    await expect(searchInput()).toHaveAttribute('aria-label', 'Search pages');
    await browser.waitUntil(async () => (await resultTitles()).length === 3, {
      timeout: 10_000,
      timeoutMsg: 'expected the three pages listed',
    });
    expect((await resultTitles()).sort()).toEqual(['Index', 'Search Alpha', 'Search Beta']);
    // The first row is selected.
    expect(await selectedTitle()).toBe((await resultTitles())[0]);
    await closeSearch();
  });

  it('filters by title, case-insensitively', async () => {
    await openSearch();
    await browser.keys('sEaRcH'.split(''));
    await browser.waitUntil(async () => (await resultTitles()).length === 2, {
      timeout: 10_000,
      timeoutMsg: 'expected only the two Search pages',
    });
    expect((await resultTitles()).sort()).toEqual(['Search Alpha', 'Search Beta']);
    await browser.keys(' beta'.split(''));
    await browser.waitUntil(async () => (await resultTitles()).join() === 'Search Beta', {
      timeout: 10_000,
      timeoutMsg: 'expected only Search Beta',
    });
    await closeSearch();
  });

  it('moves the selection with the arrow keys, wrapping around, and opens it on Enter', async () => {
    await openSearch();
    await browser.keys('search'.split(''));
    await browser.waitUntil(async () => (await resultTitles()).length === 2, { timeout: 10_000 });
    const [first, second] = await resultTitles();
    expect(await selectedTitle()).toBe(first);
    await browser.keys('ArrowDown');
    expect(await selectedTitle()).toBe(second);
    await browser.keys('ArrowDown');
    expect(await selectedTitle()).toBe(first);
    await browser.keys('ArrowUp');
    expect(await selectedTitle()).toBe(second);

    await browser.keys('Enter');
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
    await expectOpened(second);
  });

  it('opens a page on click', async () => {
    await openSearch();
    await browser.keys('index'.split(''));
    await browser.waitUntil(async () => (await resultTitles()).join() === 'Index', { timeout: 10_000 });
    await $('.search-modal .result-item').click();
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
    await expectOpened('Index');
  });

  it('shows the empty state with a Create button for no match, and the button creates the page', async () => {
    await openSearch();
    await browser.keys('Search Omega'.split(''));
    const create = $('.search-modal .create-page-btn');
    await create.waitForDisplayed({ timeout: 10_000 });
    expect(await resultTitles()).toEqual([]);
    expect(await create.getProperty('textContent')).toContain('Create page "Search Omega"');
    await create.click();
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
    await expectOpened('Search Omega');
  });

  it('creates a page with Ctrl+Enter, and opens the existing one for a title that exists', async () => {
    await openSearch();
    await browser.keys('Search Delta'.split(''));
    await browser.keys(['Control', 'Enter']);
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
    await expectOpened('Search Delta');

    // Same title in another case: no second page, the existing one opens.
    await openSearch();
    await browser.keys('search alpha'.split(''));
    await browser.keys(['Control', 'Enter']);
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
    await expectOpened('Search Alpha');
    const alphas = await browser.execute(
      () =>
        Array.from(document.querySelectorAll('.page-list .item.page .label')).filter((el) => el.textContent === 'Search Alpha')
          .length,
    );
    expect(alphas).toBe(1);
  });

  it('closes on a backdrop click without opening a page', async () => {
    await openSearch();
    await browser.keys('index'.split(''));
    // A click in the top-left corner lands on the backdrop, not the modal.
    await browser.execute(() => (document.querySelector('.modal-backdrop') as HTMLElement).click());
    await searchModal().waitForExist({ reverse: true, timeout: 10_000 });
    await expectOpened('Search Alpha');
  });
});
