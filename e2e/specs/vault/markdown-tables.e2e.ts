import { $, browser, expect } from '@wdio/globals';
import { createPage } from './new-page-helpers.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { editorInput, editorText, setEditorText } from '../editor-helpers.ts';

// Tables in the preview: a table that fits shows no scrolling; a wider one
// scrolls sideways inside its own box, with a shadow on each edge that hides
// part of it. A click on a header sorts the rows; the page's text keeps its order.

const TITLE = 'Markdown Tables';
const WIDE_COLUMNS = Array.from({ length: 14 }, (_, i) => `Column-${String(i + 1).padStart(2, '0')}`);
const BODY = [
  '| n | name |',
  '|---|------|',
  '| 137 | carrot |',
  '| 9 | apple |',
  '| 20 | banana |',
  '',
  `| ${WIDE_COLUMNS.join(' | ')} |`,
  `|${WIDE_COLUMNS.map(() => '---').join('|')}|`,
  `| ${WIDE_COLUMNS.map((c) => c.toLowerCase()).join(' | ')} |`,
  '',
].join('\n');

// The small table comes first, the wide one right after it.
const SORTED = '[data-testid="page-preview"] .md-table:not(.md-table ~ .md-table)';
const WIDE = '[data-testid="page-preview"] .md-table ~ .md-table';

/** Scroll state and edge shadows of the n-th table box (1-based). */
function tableState(n: number) {
  return browser.execute((i) => {
    const box = document.querySelectorAll<HTMLElement>('[data-testid="page-preview"] .md-table')[i - 1];
    const scroll = box?.querySelector<HTMLElement>('.md-table-scroll');
    if (!box || !scroll) return null;
    return {
      overflows: scroll.scrollWidth > scroll.clientWidth + 1,
      start: box.hasAttribute('data-overflow-start'),
      end: box.hasAttribute('data-overflow-end'),
      boxRight: box.getBoundingClientRect().right,
      vw: document.documentElement.clientWidth,
    };
  }, n);
}

function firstColumn(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="page-preview"] .md-table')[0]?.querySelectorAll('tbody tr') ?? []).map(
      (tr) => (tr as HTMLTableRowElement).cells[0]?.textContent?.trim() ?? '',
    ),
  );
}

/**
 * Waits until the preview's DOM has been quiet for 500 ms. The old renderer
 * drew the preview a second time a moment after the first, which replaced the
 * tables (and with them a sort or a scroll position); the current one renders
 * once, so this only guards against a late re-render.
 */
async function previewSettled() {
  // No executeAsync here: the observer keeps the time of the last change on the window.
  await browser.waitUntil(
    () =>
      browser.execute(() => {
        const w = window as unknown as { __previewQuietSince?: number; __previewObserved?: Element };
        const root = document.querySelector('[data-testid="page-preview"]');
        if (!root) return false;
        if (w.__previewObserved !== root) {
          w.__previewObserved = root;
          w.__previewQuietSince = performance.now();
          new MutationObserver(() => (w.__previewQuietSince = performance.now())).observe(root, {
            childList: true,
            subtree: true,
            attributes: true,
          });
        }
        return performance.now() - (w.__previewQuietSince ?? 0) >= 500;
      }),
    { timeout: 10_000, interval: 100, timeoutMsg: 'the preview kept changing' },
  );
}

async function scrollWide(to: 'start' | 'end') {
  await browser.execute((where) => {
    const scroll = document.querySelectorAll<HTMLElement>('[data-testid="page-preview"] .md-table-scroll')[1];
    scroll.scrollLeft = where === 'end' ? scroll.scrollWidth : 0;
  }, to);
}

async function expectWideTableScrolls() {
  await previewSettled();
  await scrollWide('start');
  await browser.waitUntil(async () => (await tableState(2))?.end === true, {
    timeout: 5_000,
    timeoutMsg: 'the wide table shows no shadow on its hidden end',
  });
  const atStart = await tableState(2);
  expect(atStart).toMatchObject({ overflows: true, start: false, end: true });
  // The table's box stays inside the page; the table scrolls inside it.
  expect(atStart!.boxRight <= atStart!.vw + 0.5).toBe(true);

  await scrollWide('end');
  await browser.waitUntil(async () => (await tableState(2))?.start === true, {
    timeout: 5_000,
    timeoutMsg: 'scrolled to its end, the wide table shows no shadow on its start',
  });
  expect(await tableState(2)).toMatchObject({ start: true, end: false });
  await scrollWide('start');
}

describe('markdown tables in the preview', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await createPage(TITLE);
    const textarea = editorInput();
    await textarea.waitForExist({ timeout: 10_000 });
    // setValue drops the newlines in WebKitWebDriver: set the text as an input event would.
    await setEditorText(BODY);
    await browser.keys('Escape');
    await $(WIDE).waitForExist({ timeout: 10_000, timeoutMsg: 'the tables were not wrapped' });
  });

  it('scrolls only the table that does not fit, with a shadow on its hidden edge', async () => {
    expect(await tableState(1)).toMatchObject({ overflows: false, start: false, end: false });
    await expectWideTableScrolls();
  });

  it('sorts by a header click without changing the page text', async () => {
    await previewSettled();
    expect(await firstColumn()).toEqual(['137', '9', '20']);
    const header = $(`${SORTED} th:first-child`);
    await header.click();
    await browser.waitUntil(async () => (await firstColumn()).join() === '9,20,137', {
      timeout: 5_000,
      timeoutMsg: 'the first click did not sort ascending by number',
    });
    expect(await header.getAttribute('aria-sort')).toBe('ascending');
    await header.click();
    await browser.waitUntil(async () => (await firstColumn()).join() === '137,20,9', {
      timeout: 5_000,
      timeoutMsg: 'the second click did not sort descending',
    });

    // Sorting is no double click into write mode, and the source is untouched.
    await expect($('.page-editor.write-mode')).not.toExist();
    await browser.keys(['Control', 'e']);
    await $('.page-editor.write-mode').waitForExist({ timeout: 10_000, timeoutMsg: 'write mode did not open' });
    const text = await editorText();
    expect(text).toContain('| 137 | carrot |\n| 9 | apple |\n| 20 | banana |');
    await browser.keys('Escape');
    await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
    await $(WIDE).waitForExist({ timeout: 10_000 });
  });

  describe('on a phone', () => {
    before(asPhone);
    after(asDesktop);

    it('keeps the tables on screen and scrolls the wide one inside its box', async () => {
      await expectOnScreen(`${SORTED} th:first-child`);
      await previewSettled();
      await expectWideTableScrolls();
      await $(`${SORTED} th:nth-child(2)`).click();
      await browser.waitUntil(async () => (await firstColumn()).join() === '9,20,137', {
        timeout: 5_000,
        timeoutMsg: 'sorting by name did not reorder the rows on a phone',
      });
    });
  });
});
