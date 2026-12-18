import { $, $$, browser, expect } from '@wdio/globals';
import { ATTACHMENTS_PAGE_UUID } from '../../fixtures/attachments.ts';
import { editorInput } from '../editor-helpers.ts';

// The image and PDF viewer plugins (`src/lib/viewers/image`, `…/pdf`): a
// `cerbo:` link to an image or PDF attachment opens it in Cerbo, and the
// toolbar names the object's type and title. The fixture
// (`e2e/fixtures/attachments.ts`) holds "dot.png", the 2-page "paper.pdf" and
// the page "Files" linking to both.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const text = async (id: string) => (await byTestId(id).getProperty('textContent'))?.toString().trim();

async function openFiles() {
  const page = $(`.page-list .item.page[data-uuid="${ATTACHMENTS_PAGE_UUID}"] .page-btn`);
  await page.waitForExist({ timeout: 30_000 });
  // At start the app opens its first page itself; click until "Files" shows.
  await browser.waitUntil(
    async () => {
      if ((await $$('[data-cerbo-link]').length) === 2) return true;
      await page.click();
      await browser.pause(500);
      return (await $$('[data-cerbo-link]').length) === 2;
    },
    { timeout: 20_000, interval: 250, timeoutMsg: 'the page "Files" never showed its links' },
  );
}

/** Click the `i`th cerbo: link of the open page's preview. */
async function clickLink(i: number) {
  await browser.execute((n) => document.querySelectorAll<HTMLElement>('[data-cerbo-link]')[n].click(), i);
}

describe('image and PDF viewers', () => {
  before(openFiles);

  it('names a page in the toolbar as a Note', async () => {
    expect(await text('toolbar-object-type')).toBe('Note');
  });

  it('shows an image attachment', async () => {
    await clickLink(0);
    await byTestId('image-viewer').waitForExist({ timeout: 10_000 });
    await browser.waitUntil(async () => (await text('image-size')) === '1 × 1', {
      timeout: 10_000,
      timeoutMsg: 'the image never loaded',
    });
    expect(await text('toolbar-object-type')).toBe('Image');
    expect(await text('toolbar-object-title')).toBe('dot.png');
    await expect(byTestId('viewer-open-externally')).toExist();
    await expect(editorInput()).not.toExist();
  });

  it('shows every page of a PDF attachment', async () => {
    await openFiles();
    await clickLink(1);
    await byTestId('pdf-viewer').waitForExist({ timeout: 10_000 });
    await browser.waitUntil(async () => (await text('pdf-page-count')) === '2 pages', {
      timeout: 20_000,
      timeoutMsg: 'the PDF never loaded',
    });
    expect(await text('toolbar-object-type')).toBe('PDF');
    expect(await text('toolbar-object-title')).toBe('paper.pdf');
    // The first page is drawn, with ink on it.
    await browser.waitUntil(
      () =>
        browser.execute(() => {
          const c = document.querySelector<HTMLCanvasElement>('[data-testid="pdf-page"][data-page="1"]');
          if (!c || c.dataset.rendered !== 'true') return false;
          const data = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
          for (let i = 0; i < data.length; i += 4) if (data[i] < 128 && data[i + 3] > 0) return true;
          return false;
        }),
      { timeout: 20_000, timeoutMsg: 'page 1 of the PDF was never drawn' },
    );
    expect(await $$('[data-testid="pdf-page"]').length).toBe(2);
  });

  it('zooms', async () => {
    const width = () =>
      browser.execute(() => document.querySelector<HTMLElement>('[data-testid="pdf-page"]')!.getBoundingClientRect().width);
    const before = await width();
    await $('button[aria-label="Zoom in"]').click();
    await browser.waitUntil(async () => (await text('pdf-zoom')) === '125%', { timeout: 5_000 });
    await browser.waitUntil(async () => Math.abs((await width()) / before - 1.25) < 0.02, {
      timeout: 5_000,
      timeoutMsg: 'the page did not grow by 25%',
    });
  });
});
