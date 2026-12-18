import { $, browser, expect } from '@wdio/globals';
import { LARGE_PAGE_UUID } from '../../fixtures/large-page.ts';
import { asDesktop, asPhone } from '../phone.ts';

// Spec `lazy-code-highlighting` (design D6): the 137 KB fixture page has 137
// fenced code blocks. The preview colours a block when it comes near the
// view, so the last one is coloured within 1 s of scrolling to it. Before
// the scroll it is still plain text once the preview uses the lazy
// highlighter (`pre[data-lang]`).

const PREVIEW = '[data-testid="page-preview"]';
const COLOURED_WITHIN_MS = 1_000;

async function openLargePagePreview() {
  const row = $(`.page-list .item.page[data-uuid="${LARGE_PAGE_UUID}"] .page-btn`);
  await row.waitForDisplayed({ timeout: 30_000 });
  await browser.waitUntil(
    async () => {
      const active = await browser.execute(
        (id: string) => !!document.querySelector(`.page-list .item.page.active[data-uuid="${id}"]`),
        LARGE_PAGE_UUID,
      );
      if (!active) await row.click().catch(() => {});
      return active;
    },
    { timeout: 30_000, interval: 1_000, timeoutMsg: 'the large page did not open' },
  );
  if (await $('.page-editor.write-mode').isExisting()) await $('[data-testid="floating-mode"]').click();
  await $(`${PREVIEW} h1`).waitForExist({ timeout: 10_000 });
  await browser.waitUntil(async () => (await browser.execute((s) => document.querySelectorAll(`${s} pre`).length, PREVIEW)) >= 137, {
    timeout: 20_000,
    timeoutMsg: 'the code blocks did not render',
  });
}

/** State of the last code block: whether shiki coloured it, and whether it is a lazy block. */
const LAST_BLOCK = `(function (preview) {
  var pres = document.querySelectorAll(preview + ' pre');
  var pre = pres[pres.length - 1];
  return {
    lazy: pre.hasAttribute('data-lang'),
    coloured: pre.classList.contains('shiki') && !!pre.querySelector('span[style*="color"]'),
  };
})`;

async function lastBlock() {
  return (await browser.execute(`return ${LAST_BLOCK}(arguments[0])`, PREVIEW)) as { lazy: boolean; coloured: boolean };
}

async function colouredCount() {
  return (await browser.execute((s) => document.querySelectorAll(`${s} pre.shiki`).length, PREVIEW)) as number;
}

async function scrollToLastBlock() {
  await browser.execute((s) => {
    const pres = document.querySelectorAll(`${s} pre`);
    pres[pres.length - 1].scrollIntoView({ block: 'center' });
  }, PREVIEW);
}

function suite(phone: boolean) {
  it('colours the last code block within 1 s of scrolling to it', async () => {
    // The page list is a drawer on a phone: open the page first, then shrink.
    await openLargePagePreview();
    if (phone) await asPhone();
    // Settle: the blocks near the top are coloured, the far end is not asked for.
    await browser.pause(1_000);
    await browser.execute((s) => document.querySelector(`${s} h1`)?.scrollIntoView({ block: 'start' }), PREVIEW);
    await browser.pause(500);
    // Lazy: only the blocks near the view are coloured, not the whole page.
    // (A resize may colour a few at the far end for a moment, so the last
    // block alone is no fair witness on the phone.)
    expect((await lastBlock()).lazy).toBe(true);
    expect(await colouredCount()).toBeLessThan(30);

    await scrollToLastBlock();
    const t0 = Date.now();
    await browser.waitUntil(async () => (await lastBlock()).coloured, {
      timeout: COLOURED_WITHIN_MS,
      interval: 50,
      timeoutMsg: `the last block was not coloured ${COLOURED_WITHIN_MS} ms after scrolling to it`,
    });
    console.log(`[lazy-code-highlight] last block coloured ${Date.now() - t0} ms after the scroll`);
  });
}

describe('lazy code highlighting on desktop', () => suite(false));

describe('lazy code highlighting on a phone', () => {
  after(asDesktop);
  suite(true);
});
