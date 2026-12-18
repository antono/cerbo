import { $, browser, expect } from '@wdio/globals';
import { LARGE_PAGE_UUID } from '../../fixtures/large-page.ts';
import { asDesktop, asPhone, DESKTOP, expectOnScreen, PHONE } from '../phone.ts';

// Spec `markdown-rendering` / design D5: the page preview is rendered by
// markdown-it once per open, exists only while Preview is shown, lays out
// only the top-level blocks near the view (`content-visibility: auto`), and
// scrolls with j / k. Run on the desktop and the phone layout.

const PREVIEW = '[data-testid="page-preview"]';
const MODE = '[data-testid="floating-mode"]';

async function openLargePage() {
  await asDesktop();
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
}

async function toMode(target: 'write' | 'preview') {
  if ((await $(MODE).getAttribute('data-mode')) !== target) await $(MODE).click();
  await browser.waitUntil(async () => (await $(MODE).getAttribute('data-mode')) === target, { timeout: 10_000 });
}

const scrollTop = () => browser.execute((s) => document.querySelector<HTMLElement>(s)?.scrollTop ?? -1, PREVIEW);

function suite(resize: () => Promise<void>) {
  it('has no preview in the DOM in Write mode and renders it in Preview', async () => {
    await openLargePage();
    await resize();
    await toMode('write');
    await expect($(PREVIEW)).not.toExist();
    await toMode('preview');
    await $(`${PREVIEW} h1`).waitForExist({ timeout: 10_000 });
  });

  it('lays out only the blocks near the view, mermaid diagrams excepted', async () => {
    await resize();
    await toMode('preview');
    await $(`${PREVIEW} h1`).waitForExist({ timeout: 10_000 });
    const result = await browser.execute((s) => {
      const blocks = Array.from(document.querySelectorAll<HTMLElement>(`${s} > *`));
      const plain = blocks.filter((b) => !b.classList.contains('mermaid-diagram'));
      return {
        count: blocks.length,
        plainAuto: plain.every((b) => getComputedStyle(b).contentVisibility === 'auto'),
        mermaidAuto: blocks.some((b) => b.classList.contains('mermaid-diagram') && getComputedStyle(b).contentVisibility === 'auto'),
      };
    }, PREVIEW);
    expect(result.count).toBeGreaterThan(100);
    expect(result.plainAuto).toBe(true);
    expect(result.mermaidAuto).toBe(false);
  });

  it('scrolls with j and k', async () => {
    await resize();
    await toMode('preview');
    await $(`${PREVIEW} h1`).waitForExist({ timeout: 10_000 });
    await browser.execute((s) => document.querySelector<HTMLElement>(s)!.scrollTo({ top: 0 }), PREVIEW);
    await browser.pause(200);
    const start = await scrollTop();
    // Nothing focused: the keys reach the page.
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
    await browser.keys('j');
    await browser.waitUntil(async () => (await scrollTop()) > start, { timeout: 5_000, timeoutMsg: 'j did not scroll down' });
    const down = await scrollTop();
    await browser.keys('k');
    await browser.waitUntil(async () => (await scrollTop()) < down, { timeout: 5_000, timeoutMsg: 'k did not scroll up' });
  });
}


// The checkbox's top relative to the preview's scroller, or null when absent.
const taskTop = (label: string) =>
  browser.execute((s, l) => {
    const li = Array.from(document.querySelectorAll<HTMLElement>(`${s} li.task-list-item`)).find((e) => e.textContent?.trim() === l);
    const box = li?.querySelector('input[type="checkbox"]');
    if (!li || !box) return null;
    let scroller: HTMLElement | null = null;
    for (let n = li.parentElement; n; n = n.parentElement) {
      const oy = getComputedStyle(n).overflowY;
      if ((oy === 'auto' || oy === 'scroll') && n.scrollHeight > n.clientHeight) {
        scroller = n;
        break;
      }
    }
    return { top: box.getBoundingClientRect().top - (scroller?.getBoundingClientRect().top ?? 0), checked: (box as HTMLInputElement).checked };
  }, PREVIEW, label);

const settle = () =>
  browser.execute(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 300)))));

function taskSuite(resize: () => Promise<void>, label: string, expectedWidth: number) {
  it('keeps the view in place when a task far down the page is ticked', async () => {
    // Open on the desktop first (openLargePage sets that size), then switch.
    await openLargePage();
    await resize();
    expect(await browser.execute(() => window.innerWidth)).toBe(expectedWidth);
    await toMode('preview');
    await $(`${PREVIEW} h1`).waitForExist({ timeout: 10_000 });
    // The page text and its lookups arrive a moment after the row opens.
    await browser.pause(3_000);
    // A tick re-renders the whole preview: every block is a new element, and the
    // lazily laid out ones above the view fall back to their estimated height.
    // Bring the task into view in the middle of the page and mark its checkbox.
    await browser.execute((s, l) => {
      const li = Array.from(document.querySelectorAll<HTMLElement>(`${s} li.task-list-item`)).find((e) => e.textContent?.trim() === l)!;
      li.scrollIntoView({ block: 'center' });
      li.querySelector('input')!.setAttribute('data-e2e-tick', 'true');
      (window as unknown as { __tickEl: Element }).__tickEl = li.querySelector('input')!;
    }, PREVIEW, label);
    await settle();
    const before = (await taskTop(label))!;
    expect(before).not.toBeNull();
    await expectOnScreen('[data-e2e-tick="true"]');
    await $('[data-e2e-tick="true"]').click();
    // The preview was rendered anew: the checkbox we clicked is gone from the DOM.
    await browser.waitUntil(
      () => browser.execute(() => !(window as unknown as { __tickEl: Element }).__tickEl.isConnected),
      { timeout: 10_000, timeoutMsg: 'the preview was not re-rendered by the tick' },
    );
    await settle();
    const after = (await taskTop(label))!;
    expect(after).not.toBeNull();
    expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(3);
  });
}

describe('page preview on desktop', () => {
  suite(asDesktop);
  taskSuite(asDesktop, 'open task 60', DESKTOP.width);
});

describe('page preview on a phone', () => {
  after(asDesktop);
  suite(asPhone);
  taskSuite(asPhone, 'open task 61', PHONE.width);
});
